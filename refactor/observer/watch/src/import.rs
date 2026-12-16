//! Only transition records are imported. Earlier M1 partial samples have no
//! field breakdown. Never infer a missing component or back-fill a mobile boot.
use crate::{
    feeds::{issues, FIELDS, ROLESITES},
    ledger::{allowed, Track, KEEP, RESULTS},
};
use serde_json::Value;
use std::process::{Command, Stdio};
use u60_watch::*;
pub fn events(a: &mut Track, now: u64, until: u64, raw: &str) {
    let mut proxy = "";
    for l in raw.lines() {
        let mut parts = l.split_ascii_whitespace();
        let Some(t) = parts.next().and_then(|s| s.parse().ok()) else {
            continue;
        };
        if !within(now, t, KEEP) || t >= until {
            continue;
        }
        let k = parts.next().unwrap_or("");
        let v = parts.next().unwrap_or("");
        if parts.next().is_some() {
            continue;
        }
        match (k, v) {
            ("proxy", "ok" | "partial" | "error" | "unknown" | "stale") => {
                if proxy != v && (!proxy.is_empty() || v != "ok") {
                    a.book.push(
                        t,
                        "m1",
                        "capture",
                        "proxy",
                        if proxy.is_empty() { "none" } else { proxy },
                        v,
                        0,
                    )
                }
                proxy = v
            }
            ("selection" | "members" | "wan_event", "changed") => {
                let (kind, scope) = match k {
                    "selection" => ("choice", "proxy"),
                    "members" => ("pool", "proxy"),
                    _ => ("address", "links"),
                };
                a.book.push(t, "m1", kind, scope, "none", "changed", 0)
            }
            _ => {}
        }
    }
}
pub fn middle(a: &mut Track, t: u64, raw: &str) {
    let mut prev = String::new();
    for line in raw.lines() {
        let Ok(x) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let at = number(&x["sampled"]);
        let q = x["observed"]["proxy"].as_str().unwrap_or_default();
        if !within(t, at, KEEP) || !allowed(q, "observed attention unknown") {
            continue;
        }
        if q != prev && (!prev.is_empty() || q != "observed") {
            a.book.push(
                at,
                "m2",
                "capture",
                "proxy",
                if prev.is_empty() { "none" } else { &prev },
                q,
                0,
            );
        }
        prev = q.into();
    }
}
pub fn history(a: &mut Track, t: u64, v: &Value) {
    let mut prev = [String::new(), String::new(), String::new()];
    let Some(rows) = v["minutes"].as_array() else {
        return;
    };
    let mut last = 0;
    for minute in rows {
        let Some(edges) = minute["edges"].as_array() else {
            continue;
        };
        for x in edges {
            let stamp = number(&x["t"]);
            if !within(t, stamp, KEEP) || stamp <= last || !x["issues"].is_array() {
                continue;
            }
            if last > 0 && stamp - last > 90 {
                a.book
                    .push(stamp, "m4", "gap", "core", "none", "interval", stamp - last);
                a.issues.clear();
                prev = Default::default();
            }
            issues(a, stamp, &x["issues"]);
            for (i, who) in ROLESITES.iter().enumerate() {
                let path = x["paths"][i].as_str().unwrap_or("");
                if allowed(path, "ts wg unknown") {
                    if !prev[i].is_empty() && prev[i] != path {
                        a.book.push(stamp, "m4", "path", who, &prev[i], path, 0)
                    }
                    prev[i] = path.into()
                }
            }
            last = stamp;
        }
    }
}
fn m4() -> R<Value> {
    pin(
        "/data/u60-m4/u60-insight",
        "UNPROVISIONED_INSIGHT_BINARY",
        4194304,
    )?;
    let result = Command::new("/data/u60-m4/u60-insight")
        .arg("--history")
        .current_dir("/data/u60-m4")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .env_clear()
        .output()
        .map_err(|_| "history")?;
    if !result.status.success() || result.stdout.len() > 8388608 {
        return Err("history");
    }
    serde_json::from_slice(&result.stdout).map_err(|_| "history")
}
pub fn seed(a: &mut Track, t: u64) -> [usize; 4] {
    let mut n = [0; 4];
    let mut size = a.book.events.len();
    let start = std::fs::metadata("/data/u60-m42/sample")
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|v| v.as_secs())
        .unwrap_or(t);
    if let Ok(raw) = text("/tmp/u60-online/events", 65536) {
        events(a, t, start, &raw)
    }
    n[0] = a.book.events.len().saturating_sub(size);
    size = a.book.events.len();
    if let Ok(raw) = text("/tmp/u60-m2/events.jsonl", 524288) {
        middle(a, t, &raw)
    }
    n[1] = a.book.events.len().saturating_sub(size);
    size = a.book.events.len();
    if let Ok(v) = m4() {
        history(a, t, &v)
    }
    n[2] = a.book.events.len().saturating_sub(size);
    size = a.book.events.len();
    // Short cache survives an M4.2 process restart. Keep only previously missing
    // per-source faults and retry evidence; never rewrite the old M1 capture.
    if let Some(rows) = object("/tmp/u60-m42/recent.json", 131072)
        .ok()
        .and_then(|v| v.as_array().cloned())
    {
        for r in rows {
            let at = number(&r["at"]);
            if !within(t, at, KEEP) {
                continue;
            }
            for k in FIELDS {
                let d = &r["sources"][k];
                let result = d["result"].as_str().unwrap_or("");
                let first = d["first"].as_str().unwrap_or("");
                if !allowed(result, RESULTS) || !allowed(first, RESULTS) {
                    continue;
                }
                if d["retry"] == true {
                    a.book.push(
                        at,
                        "m11",
                        "retry",
                        k,
                        first,
                        result,
                        number(&d["first_http"]),
                    )
                }
                if result != "ok"
                    && !a
                        .book
                        .events
                        .iter()
                        .any(|x| x.src == "m11" && x.kind == "read" && x.role == k && x.t == at)
                {
                    a.book
                        .push(at, "m11", "read", k, "none", result, number(&d["http"]))
                }
            }
        }
    }
    n[3] = a.book.events.len().saturating_sub(size);
    n
}
