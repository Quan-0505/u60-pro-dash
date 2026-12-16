use crate::source::{Item, K};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write;
use u60_watch::{digest, number, within};

#[derive(Default)]
pub struct Memory {
    seq: u64,
    last_tick: u64,
    last_good: [u64; 5],
    strikes: [u64; 5],
    good: u64,
    total_fail: u64,
    retries: u64,
    saved: u64,
    selected: Option<String>,
    members: Option<String>,
    changes: [u64; 2],
    last_change: [u64; 2],
    // Ephemeral only. Connection ids, chains, user addresses and node names never enter output.
    previous: HashMap<String, (u64, u64)>,
    previous_at: u64,
    pub issues: VecDeque<Value>,
    pub issue_seen: bool,
}
pub struct Summary {
    pub detail: Value,
    pub compat: String,
}
fn list(x: &Value) -> &[Value] {
    x.as_array().map(|z| z.as_slice()).unwrap_or_default()
}
fn s(x: &Value) -> &str {
    x.as_str().unwrap_or_default()
}
fn bit(v: bool) -> u8 {
    u8::from(v)
}
fn stat(b: bool, v: u64) -> String {
    if b {
        v.to_string()
    } else {
        "na".into()
    }
}
fn signature(salt: &[u8], parts: &[String]) -> String {
    let mut a = salt.to_vec();
    a.extend_from_slice(parts.join("\0").as_bytes());
    digest(&a)[..24].to_owned()
}
fn timestamp(t: &str) -> Option<i64> {
    if !t.is_ascii() || t.len() < 20 || t.len() > 50 || t.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let num = |a, b| t.get(a..b)?.parse::<i32>().ok();
    tm.tm_year = num(0, 4)? - 1900;
    tm.tm_mon = num(5, 7)? - 1;
    tm.tm_mday = num(8, 10)?;
    tm.tm_hour = num(11, 13)?;
    tm.tm_min = num(14, 16)?;
    tm.tm_sec = num(17, 19)?;
    if !(0..12).contains(&tm.tm_mon)
        || !(1..=31).contains(&tm.tm_mday)
        || tm.tm_hour > 23
        || tm.tm_min > 59
        || tm.tm_sec > 59
    {
        return None;
    }
    let mut zone = &t[19..];
    if let Some(q) = zone.strip_prefix('.') {
        zone = q.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = if zone == "Z" {
        0
    } else {
        if zone.len() != 6 || !matches!(zone.as_bytes()[0], b'+' | b'-') || &zone[3..4] != ":" {
            return None;
        }
        let h: i64 = zone[1..3].parse().ok()?;
        let m: i64 = zone[4..].parse().ok()?;
        if h > 23 || m > 59 {
            return None;
        }
        (h * 3600 + m * 60) * if zone.starts_with('-') { -1 } else { 1 }
    };
    Some(unsafe { libc::timegm(&mut tm) } - offset)
}
fn tested(node: Option<&(&Value, &str)>, at: u64) -> &'static str {
    let Some(&(v, url)) = node else {
        return "unknown";
    };
    let test = if url.is_empty() {
        v
    } else {
        v["extra"].get(url).unwrap_or(v)
    };
    let Some(h) = list(&test["history"]).last() else {
        return "unknown";
    };
    if !timestamp(s(&h["time"])).is_some_and(|q| q > 0 && within(at, q as u64, 660)) {
        return "unknown";
    }
    if test["alive"] == false || number(&h["delay"]) == 0 {
        "failed"
    } else {
        "tested"
    }
}
#[derive(Default)]
struct Group {
    role: &'static str,
    active: u64,
    rx: u64,
    bytes: u64,
    hits: u64,
    rules: u64,
    ongoing: u64,
    new_rx: u64,
    common: u64,
    reset: u64,
}
fn leaf<'a>(mut k: &'a str, idx: &HashMap<&str, usize>, p: &'a Value) -> Option<&'a str> {
    for _ in 0..=idx.len() {
        if k.is_empty() {
            return None;
        }
        if idx.contains_key(k) {
            k = s(&p[k]["now"])
        } else {
            return Some(k);
        }
    }
    None
}
fn observe_change(old: &mut Option<String>, key: &str, n: &mut u64, at: &mut u64, now: u64) {
    if key == "na" {
        return;
    }
    if old.as_deref().is_some_and(|v| v != key) {
        *n += 1;
        *at = now
    }
    *old = Some(key.to_owned());
}
pub fn reduce(mem: &mut Memory, src: &mut [Item; 5], at: u64, tick: u64, salt: &[u8]) -> Summary {
    let vals = src
        .each_ref()
        .map(|v| v.value.as_ref().unwrap_or(&Value::Null));
    let [cfg, p, providers, rules, connections] = vals;
    let groups = list(&cfg["proxy-groups"]);
    let mut idx = HashMap::new();
    let mut nodes = HashMap::new();
    let mut names = HashMap::new();
    for (i, n) in list(&cfg["proxies"]).iter().enumerate() {
        let key = s(&n["name"]);
        names.insert(key, format!("P{}", i + 1));
        nodes.insert(key, (&p[key], ""));
    }
    let mut serial = 0;
    if let Some(pr) = providers.as_object() {
        for (_, v) in pr.iter().filter(|(_, v)| v["vehicleType"] == "HTTP") {
            for n in list(&v["proxies"]) {
                serial += 1;
                let key = s(&n["name"]);
                names.entry(key).or_insert_with(|| {
                    nodes.insert(key, (n, s(&v["testUrl"])));
                    format!("S{serial}")
                });
            }
        }
    }
    let mut missing = 0u64;
    let mut selections = vec![];
    let mut members = vec![];
    let mut details = Vec::new();
    for (i, c) in groups.iter().enumerate() {
        let key = s(&c["name"]);
        idx.insert(key, i);
        names.insert(key, format!("G{}", i + 1));
        let g = &p[key];
        let all = list(&g["all"]);
        let choice = s(&g["now"]);
        if all.is_empty()
            || choice.is_empty()
            || !all.iter().all(Value::is_string)
            || !all.iter().any(|x| x == choice)
        {
            missing += 1
        }
        let role = if g["type"] == "URLTest" {
            "urltest"
        } else if c.get("use").is_some() {
            "provider"
        } else if all.len() == 1 {
            "alias"
        } else {
            "selector"
        };
        details.push(Group {
            role,
            ..Group::default()
        });
        selections.extend([key.to_owned(), choice.to_owned()]);
        members.extend([
            key.to_owned(),
            s(&g["type"]).to_owned(),
            all.len().to_string(),
        ]);
        members.extend(all.iter().map(|q| s(q).to_owned()));
    }
    let mut reject = [false; 4];
    let mut cn = false;
    for r in list(rules) {
        let ex = &r["extra"];
        if ex["disabled"] == true {
            continue;
        }
        let k = s(&r["proxy"]);
        let tag = s(&r["payload"]).to_ascii_lowercase();
        let kind = s(&r["type"]).to_ascii_lowercase();
        if let Some(&i) = idx.get(k) {
            let g = &mut details[i];
            g.rules += 1;
            g.hits = g.hits.saturating_add(number(&ex["hitCount"]));
            g.role = match tag.as_str() {
                "google" => "general",
                "telegram" => "tg",
                "category-ai-!cn" => "ai",
                _ => g.role,
            };
        }
        if matches!(kind.as_str(), "geoip" | "geosite") && tag == "cn" && k == "DIRECT" {
            cn = true
        }
        if kind == "and" && k == "REJECT" && tag.contains("udp") && tag.contains("443") {
            reject[0] = true;
            reject[1] |= tag.contains("category-ai");
            reject[2] |= tag.contains("google");
            reject[3] |= cn && !tag.contains("geosite") && !tag.contains("geoip")
        }
    }
    let complete = missing == 0
        && !groups.is_empty()
        && groups
            .iter()
            .all(|g| leaf(s(&g["name"]), &idx, p).is_some());
    let signatures = if complete {
        [signature(salt, &selections), signature(salt, &members)]
    } else {
        ["na".into(), "na".into()]
    };
    let [sel, member] = &signatures;
    observe_change(
        &mut mem.selected,
        sel,
        &mut mem.changes[0],
        &mut mem.last_change[0],
        at,
    );
    observe_change(
        &mut mem.members,
        member,
        &mut mem.changes[1],
        &mut mem.last_change[1],
        at,
    );
    let roles = ["ai", "general", "tg"];
    let mapped = roles
        .iter()
        .all(|k| details.iter().filter(|q| q.role == *k).count() == 1);
    let flow_ready = src[4].ok() && complete && mapped && src[3].ok();
    let mut next = HashMap::new();
    let paired = flow_ready && within(tick, mem.previous_at, 95) && tick > mem.previous_at;
    let mut invalid_id = false;
    for c in list(connections) {
        let id = s(&c["id"]);
        let down = number(&c["download"]);
        let mut mask = 0u64;
        for name in list(&c["chains"]) {
            if let Some(&i) = idx.get(s(name)) {
                mask |= 1u64 << i
            }
        }
        let id_ok = !id.is_empty() && id.len() <= 128 && next.len() < 8192;
        if !id_ok || next.insert(id.to_string(), (down, mask)).is_some() {
            invalid_id = true
        }
        for (i, d) in details.iter_mut().enumerate() {
            if mask & (1u64 << i) == 0 {
                continue;
            }
            d.active += 1;
            d.rx += u64::from(down > 0);
            d.bytes = d.bytes.saturating_add(down);
            if !paired || !id_ok {
                continue;
            }
            match mem.previous.get(id) {
                Some(&(old, oldmask)) if oldmask & (1u64 << i) != 0 => {
                    d.common += 1;
                    if down > old {
                        d.ongoing += 1
                    } else if down < old {
                        d.reset += 1
                    }
                }
                None if down > 0 => d.new_rx += 1,
                _ => {}
            }
        }
    }
    mem.previous_at = if flow_ready && !invalid_id { tick } else { 0 };
    mem.previous = if mem.previous_at > 0 {
        next
    } else {
        HashMap::new()
    };
    let known = paired && !invalid_id;
    let ok = src.each_ref().map(Item::ok);
    let status = if !ok[0] || !ok[1] {
        "error"
    } else if !ok.iter().all(|&v| v) || !complete || !mapped {
        "partial"
    } else {
        "ok"
    };
    let fault = if !ok[0] {
        "config"
    } else if !ok[1] {
        "controller"
    } else if !complete {
        "mapping"
    } else if !ok[2] {
        "providers"
    } else if !ok[3] {
        "rules"
    } else if !mapped {
        "roles"
    } else if !ok[4] {
        "connections"
    } else {
        "none"
    };
    let dns = &cfg["dns"];
    let doh = list(&dns["nameserver"])
        .iter()
        .filter(|x| s(x).starts_with("https://"))
        .count();
    let [quic, ai, google, after] = reject.map(|v| stat(ok[3], u64::from(v)));
    let mut compat=format!("proxy={status} groups={} mapped_missing={missing} provider_ok={} rules_ok={} connections_ok={} mode_rule_cfg={} persist_choice={} dns_enabled_cfg={} dns_doh_cfg={doh} dns_ipv6_cfg={} quic_reject={quic} quic_ai={ai} quic_google={google} quic_after_cn={after} selection_sig={sel} members_sig={member}",
 groups.len(),bit(ok[2]),bit(ok[3]),bit(ok[4]),bit(cfg["mode"]=="rule"),bit(cfg["profile"]["store-selected"]==true),bit(dns["enable"]==true),bit(dns["ipv6"]==true));
    let mut rows = json!({});
    for (i, d) in details.iter().enumerate() {
        let g = &p[s(&groups[i]["name"])];
        let k = s(&g["now"]);
        let current = leaf(k, &idx, p);
        let mut alt = [0u64; 3];
        let mut seen = HashSet::new();
        let all = list(&g["all"]);
        let fixed = if s(&g["fixed"]).is_empty() {
            "none"
        } else if all.contains(&g["fixed"]) {
            "matched"
        } else {
            "unmatched"
        };
        for m in all {
            let z = leaf(s(m), &idx, p);
            if z != current && seen.insert(z.unwrap_or(s(m))) {
                let cls = tested(z.and_then(|v| nodes.get(v)), at);
                alt[match cls {
                    "tested" => 0,
                    "failed" => 2,
                    _ => 1,
                }] += 1
            }
        }
        let name = |k: &str| names.get(k).map(String::as_str).unwrap_or("na");
        let evidence = tested(current.and_then(|k| nodes.get(k)), at);
        let total = alt.iter().sum::<u64>();
        let _=write!(compat,"\ngroup=G{} role={} now={} leaf={} manual=unknown fixed={fixed} members={} active={} rx_flows={} rx_bytes={} current_test={evidence} alternatives={total} tested_backups={} unknown_backups={} failed_backups={} rules={} hits={}",
    i+1,d.role,name(k),name(current.unwrap_or("")),all.len(),stat(ok[4],d.active),stat(ok[4],d.rx),stat(ok[4],d.bytes),alt[0],alt[1],alt[2],stat(ok[3],d.rules),stat(ok[3],d.hits));
        if mapped && roles.contains(&d.role) {
            let mode = if !flow_ready {
                "unknown"
            } else if d.active == 0 {
                "idle"
            } else if !known {
                "baseline"
            } else if d.ongoing > 0 {
                "progress"
            } else if d.new_rx > 0 {
                "new_rx"
            } else if d.reset > 0 {
                "reset"
            } else {
                "quiet"
            };
            rows[d.role] = json!({"mode":mode,"active":flow_ready.then_some(d.active),"rx":flow_ready.then_some(d.rx),
   "progress":known.then_some(d.ongoing),"new_rx":known.then_some(d.new_rx),"paired":known.then_some(d.common),
   "reset":known.then_some(d.reset),"transport":evidence});
        }
    }
    mem.seq += 1;
    if status == "ok" {
        mem.good = at
    } else {
        mem.total_fail += 1
    }
    let mut probes = json!({});
    let mut incident = status != "ok";
    for i in 0..5 {
        let v = &src[i];
        if v.ok() {
            mem.last_good[i] = at;
            mem.strikes[i] = 0
        } else {
            mem.strikes[i] += 1
        }
        let mut info = v.info();
        info["last_good"] = json!(mem.last_good[i]);
        info["consecutive"] = json!(mem.strikes[i]);
        if v.tried {
            mem.retries += 1;
            incident = true;
            if v.ok() {
                mem.saved += 1
            }
        }
        probes[K[i]] = info
    }
    mem.issue_seen = incident;
    if incident {
        mem.issues
            .push_back(json!({"at":at,"state":status,"reason":fault,"sources":probes}));
        while mem.issues.len() > 32 {
            mem.issues.pop_front();
        }
    }
    let dt = tick
        .checked_sub(mem.last_tick)
        .filter(|_| mem.last_tick != 0);
    mem.last_tick = tick;
    let detail = json!({"schema":11,"at":at,"tick":tick,"seq":mem.seq,"state":status,"reason":fault,"sources":probes,
 "mapped_missing":missing,"groups":groups.len(),"roles":rows,"elapsed_s":dt,"good_at":mem.good,"failures":mem.total_fail,
 "retry_count":mem.retries,"recovered":mem.saved,"changes":mem.changes,"last_change":mem.last_change,
 "controller":if !ok[1]{"unavailable"}else if !complete{"incomplete"}else{"available"},
 "comparison":if invalid_id{"unknown"}else if known{"paired"}else{"baseline"}});
    Summary { detail, compat }
}
