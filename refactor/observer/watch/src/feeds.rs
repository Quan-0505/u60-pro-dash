//! Cross-source adapters: keep only enumerated observations.
//! Raw descriptions, keys, addresses, controller and client data are not copied.
use crate::endpoints::{self, ORDER};
use crate::ledger::{allowed, word, Track, ISSUES, KEEP, RESULTS};
use serde_json::{json, Value as V};
use std::collections::BTreeSet;
use u60_watch::*;
pub const FIELDS: [&str; 5] = ["config", "proxies", "providers", "rules", "connections"];
pub const ROLES: [&str; 3] = ["ai", "general", "tg"];
pub const ROLESITES: [&str; 3] = ["3", "4", "5"];
const BUSINESS:&str="unverified expected web_response auth_required access rate_limit remote_error redirect other_response timeout connect_tls no_http";
const FLOW: &str = "baseline unknown progress quiet reset new_rx idle";
fn list(x: &V) -> &[V] {
    x.as_array().map(|v| v.as_slice()).unwrap_or_default()
}
fn s(x: &V) -> &str {
    x.as_str().unwrap_or("")
}
fn val<'a>(x: &'a V, opts: &str) -> &'a str {
    word(s(x), opts)
}
fn bounded(x: &V, max: u64) -> Option<u64> {
    x.as_u64().filter(|q| *q <= max)
}
fn good(x: &V, key: &str, t: u64, u: u64, max: u64) -> bool {
    let at = number(&x[key]);
    let mt = number(&x["tick"]);
    within(t, at, max) && within(u, mt, max + 10) && t.abs_diff(at).abs_diff(u.abs_diff(mt)) < 12
}
/// The SSH reader rebuilds the public DTO from an allowlist instead of
/// returning any JSON supplied by a writer unfiltered.
pub fn clean_proxy(x: &V, t: u64, u: u64) -> Option<V> {
    if x["schema"] != 11 || !good(x, "at", t, u, 95) || !allowed(s(&x["state"]), "ok partial error")
    {
        return None;
    }
    let mut o = json!({"at":number(&x["at"]),"state":val(&x["state"],"ok partial error"),"reason":val(&x["reason"],"none config controller mapping providers rules roles connections"),
  "controller":val(&x["controller"],"available unavailable incomplete"),
  "comparison":val(&x["comparison"],"paired baseline unknown"),"roles":{},"sources":{}});
    for k in [
        "seq",
        "elapsed_ms",
        "elapsed_s",
        "good_at",
        "failures",
        "retry_count",
        "recovered",
        "mapped_missing",
        "groups",
    ] {
        o[k] = json!(bounded(&x[k], 9999999999))
    }
    for k in FIELDS {
        let a = &x["sources"][k];
        if !allowed(s(&a["result"]), RESULTS)
            || !allowed(s(&a["first"]), RESULTS)
            || !a["retry"].is_boolean()
        {
            return None;
        }
        let mut v = json!({"result":val(&a["result"],RESULTS),"first":val(&a["first"],RESULTS),"retry":a["retry"]==true});
        for key in [
            "first_http",
            "http",
            "bytes",
            "ms",
            "last_good",
            "consecutive",
        ] {
            v[key] = json!(bounded(&a[key], 9999999999))
        }
        o["sources"][k] = v;
    }
    for k in ROLES {
        let a = &x["roles"][k];
        let mut v = json!({"mode":val(&a["mode"],FLOW),"transport":val(&a["transport"],"tested failed unknown")});
        for key in ["rx", "active", "paired", "new_rx", "progress", "reset"] {
            v[key] = json!(bounded(&a[key], 1000000))
        }
        o["roles"][k] = v;
    }
    Some(o)
}
fn sample_diag(a: &mut Track, d: &V) {
    let t = number(&d["at"]);
    if d["schema"] != 11 || !a.fresh("proxy", t) {
        return;
    }
    let state = val(&d["state"], "ok partial error");
    a.note(
        t,
        "m11",
        "capture",
        "proxy",
        state,
        number(&d["elapsed_ms"]),
        state != "ok",
    );
    for k in FIELDS {
        let q = &d["sources"][k];
        let now = val(&q["result"], RESULTS);
        a.note(t, "m11", "read", k, now, number(&q["http"]), now != "ok");
        if q["retry"] == true {
            a.book.push(
                t,
                "m11",
                "retry",
                k,
                val(&q["first"], RESULTS),
                now,
                number(&q["first_http"]),
            );
        }
    }
    for k in ROLES {
        let r = &d["roles"][k];
        let mode = val(&r["mode"], FLOW);
        a.note(
            t,
            "m11",
            "flow",
            k,
            mode,
            number(&r["progress"]) + number(&r["new_rx"]),
            false,
        );
    }
    for (i, k) in ["choice", "pool"].iter().enumerate() {
        let when = number(&d["last_change"][i]);
        if within(t, when, KEEP) && a.fresh(k, when) {
            a.book.push(when, "m11", k, "proxy", "none", "changed", 0);
        }
    }
}
fn links(a: &mut Track, t: u64) {
    let status = text("/tmp/u60-online/status", 8192).unwrap_or_default();
    let line = status.lines().next().unwrap_or("");
    let get = |k: &str| field(line, k).unwrap_or("");
    let at = get("sampled").parse().unwrap_or(0);
    let ok = get("schema") == "1" && within(t, at, 18);
    a.feed(t, "links", ok);
    if !ok || !a.fresh("links", at) {
        return;
    }
    a.note(
        at,
        "m1",
        "wan",
        "links",
        word(get("wan"), "addressed unknown"),
        0,
        get("wan") != "addressed",
    );
    a.note(
        at,
        "m1",
        "dns",
        "links",
        word(get("dns_sockets"), "bound check"),
        0,
        get("dns_sockets") != "bound",
    );
    if let Ok(m) = get("address_change_at").parse::<u64>() {
        if within(t, m, KEEP) && a.fresh("wan-address", m) {
            a.book
                .push(m, "m1", "address", "links", "none", "changed", 0)
        }
    }
}
fn proxy(a: &mut Track, t: u64, u: u64) {
    let v = object(PROXY, 32768).unwrap_or_default();
    let ok = clean_proxy(&v, t, u).is_some();
    a.feed(t, "proxy", ok);
    if ok {
        sample_diag(a, &v)
    }
}
pub fn mesh(a: &mut Track, v: &V, t: u64, u: u64) {
    let good = v["version"] == 3
        && good(v, "sampled", t, u, 25)
        && list(&v["sites"]).len() == 3
        && (3..=5).all(|i| list(&v["sites"]).iter().filter(|g| g["site"] == i).count() == 1);
    a.feed(t, "mesh", good);
    let at = number(&v["sampled"]);
    if !good || !a.fresh("mesh", at) {
        return;
    }
    let g = number(&v["guards"]);
    let ready = g == 9 && v["layout"] == true;
    a.note(
        at,
        "m3",
        "guard",
        "mesh",
        if ready { "ok" } else { "check" },
        g,
        !ready,
    );
    for row in list(&v["sites"]) {
        let id = ROLESITES[(number(&row["site"]) - 3) as usize];
        let path = val(&row["path"], "wg ts");
        a.note(at, "m3", "path", id, path, 0, path != "wg");
        for (key, name, max) in [("wg", "wg", 35), ("ts", "standby", 300)] {
            let raw = &row[format!("{key}_age_s")];
            let q = if bounded(raw, max).is_some_and(|age| age + t - at <= max) {
                val(&row[key], "up down")
            } else {
                "stale"
            };
            a.note(at, "m3", name, id, q, 0, q != "up")
        }
        a.note(
            at,
            "m3",
            "verify",
            id,
            if row["verified"] == true {
                "ok"
            } else {
                "check"
            },
            0,
            row["verified"] != true,
        );
    }
}
fn scope(x: &V) -> &'static str {
    let n = number(&x["s"]);
    if s(&x["k"]).starts_with("service_") && (1..=3).contains(&n) {
        ROLES[n as usize - 1]
    } else if (3..=5).contains(&n) {
        ROLESITES[n as usize - 3]
    } else {
        "all"
    }
}
pub fn issues(a: &mut Track, t: u64, v: &V) {
    let mut z = BTreeSet::new();
    for e in list(v) {
        let k = s(&e["k"]);
        let role = scope(e);
        let key = (k.to_owned(), role.to_owned());
        if !allowed(k, ISSUES) || !z.insert(key.clone()) {
            continue;
        }
        if !a.issues.contains(&key) {
            a.book
                .push(t, "m4", "issue", role, "none", k, number(&e["l"]).min(3));
        }
    }
    for (k, role) in a.issues.difference(&z) {
        a.book.push(t, "m4", "issue", role, k, "restored", 0)
    }
    a.issues = z;
}
fn core(a: &mut Track, t: u64, u: u64) {
    let v = object(M4, 65536).unwrap_or_default();
    let x = &v["sample"];
    let at = number(&x["at"]);
    let ok = v["schema"] == 4 && good(x, "at", t, u, 25) && v["issues"].is_array();
    a.feed(t, "core", ok);
    if !ok || !a.fresh("m4", at) {
        return;
    }
    issues(a, at, &v["issues"]);
    let listening = val(&x["flow"]["listeners"], "ok bad unknown");
    a.note(
        at,
        "m4",
        "service",
        "proxy",
        listening,
        0,
        listening != "ok",
    );
}
pub fn business(a: &mut Track, x: &V, t: u64, u: u64) {
    let at = number(&x["at"]);
    let age = x["age"].as_u64();
    if !good(x, "at", t, u, 300)
        || list(&x["rows"]).len() != 3
        || age.is_none_or(|v| v > 300 - (t - at))
    {
        if a.stamps.remove("business").is_some() {
            a.book
                .push(t, "m4", "business", "business", "fresh", "stale", 0)
        }
        return;
    }
    let test = at - age.unwrap_or(0);
    if a.stamps
        .get("business")
        .is_some_and(|q| q.abs_diff(test) <= 1)
    {
        return;
    }
    a.stamps.insert("business".into(), test);
    for (i, row) in list(&x["rows"]).iter().enumerate() {
        let state = val(&row["result"], BUSINESS);
        if !matches!(state, "unverified" | "unknown") {
            a.book.push(
                test,
                "m4",
                "business",
                ROLES[i],
                "none",
                state,
                number(&row["http"]).min(599),
            );
        }
    }
}
pub fn peers(a: &mut Track, v: &V, c: &V, t: u64, u: u64) {
    let q = &v["s"];
    let at = number(&q["at"]);
    let ok = v["schema"] == 41
        && list(&v["view"]).len() == 5
        && list(&q["peers"]).len() == 5
        && good(q, "at", t, u, 14);
    a.feed(t, "peers", ok);
    if ok && a.fresh("peers", at) {
        for (i, k) in ORDER.iter().take(2).enumerate() {
            let p = &q["peers"][i];
            let mode = val(&v["view"][i]["state"], "grace quiet active unknown");
            a.note(at, "m41", "state", k, mode, 0, false);
            let ka = match number(&p["ka"]) {
                25 => "25",
                600 => "600",
                _ => "unknown",
            };
            a.note(at, "m41", "keepalive", k, ka, 0, ka == "unknown");
        }
    }
    let current = good(c, "at", t, u, 14) && list(&c["writes"]).len() == 2;
    a.feed(t, "keeper", current);
    if current && a.fresh("control", number(&c["at"])) {
        let at = number(&c["at"]);
        a.note(
            at,
            "m41",
            "control",
            "keeper",
            if c["ok"] == true { "ok" } else { "paused" },
            0,
            c["ok"] != true,
        );
        for (i, k) in ORDER.iter().take(2).enumerate() {
            if let Some(n) = a.increment(&format!("writes-{k}"), number(&c["writes"][i])) {
                a.book.push(at, "m41", "write", k, "none", "recorded", n);
            }
        }
    }
}
pub fn drops(a: &mut Track, v: &V, t: u64) {
    if v["schema"] != 41 || !v["events"].is_array() {
        return;
    }
    for e in list(&v["events"]) {
        let at = number(&e["at"]);
        if !within(t, at, KEEP) {
            continue;
        }
        let id = match s(&e["kind"]) {
            "gap" => {
                a.book.push(at, "m41", "gap", "peers", "none", "gap", 0);
                continue;
            }
            "e5" => "e5",
            "f50" => "f50",
            "unknown" => "all",
            _ => continue,
        };
        let n = ["primary_tx", "primary_rx", "shared_tx", "shared_rx"]
            .iter()
            .map(|k| number(&e[k]).min(1000000000))
            .sum::<u64>();
        let role = if n == 1 && e["shared_tx"] == 1 && number(&e["burst"]) >= 20 {
            id
        } else {
            "all"
        };
        if n > 0 {
            a.book.push(at, "m41", "drop", role, "none", "recorded", n)
        }
    }
}
fn drop_log(a: &mut Track, t: u64, serial: u64) {
    if a.stamps.get("serial") == Some(&serial) {
        return;
    }
    let v = object("/tmp/u60-m41/events.json", 1048576).unwrap_or_default();
    let ok = v["schema"] == 41 && v["serial"] == serial && v["events"].is_array();
    if ok {
        drops(a, &v, t);
        a.stamps.insert("serial".into(), serial);
        a.stamps.remove("miss");
        a.feed(t, "overlay", true)
    } else if a.increment("miss", t).is_some() {
        a.feed(t, "overlay", false)
    }
}
pub fn poll(a: &mut Track, t: u64, u: u64) {
    a.clock(t, u);
    links(a, t);
    proxy(a, t, u);
    mesh(
        a,
        &object("/tmp/u60-m2/mesh.json", 8192).unwrap_or_default(),
        t,
        u,
    );
    let p = object("/tmp/u60-m2/snapshot.json", 65536).unwrap_or_default();
    let stamp = number(&p["sampled"]);
    let fresh = p["schema"] == 2 && within(t, stamp, 25);
    a.feed(t, "m2", fresh);
    if fresh && a.fresh("m2", stamp) {
        let state = val(&p["proxy"]["state"], "observed attention unknown");
        a.note(
            stamp,
            "m2",
            "capture",
            "proxy",
            state,
            0,
            state != "observed",
        );
    }
    core(a, t, u);
    business(
        a,
        &object("/tmp/u60-m4/business.json", 8192).unwrap_or_default(),
        t,
        u,
    );
    let v = object(M41, 32768).unwrap_or_default();
    let c = object("/tmp/u60-m41/control.json", 8192).unwrap_or_default();
    peers(a, &v, &c, t, u);
    if v["schema"] == 41 {
        drop_log(a, t, number(&v["serial"]))
    }
    if a.stamps
        .get("endpoint-clock")
        .is_none_or(|z| u.saturating_sub(*z) >= 20)
    {
        let cur = endpoints::sample().ok();
        a.feed(t, "endpoints", cur.is_some());
        if let (Some(prev), Some(next)) = (a.end, cur) {
            for (i, k) in ORDER.iter().enumerate() {
                if let Some(code) = endpoints::change(prev[i], next[i]) {
                    a.book.push(t, "wg", "endpoint", k, "none", code, 0)
                }
            }
        }
        a.end = cur;
        a.stamps.insert("endpoint-clock".into(), u);
    }
}
