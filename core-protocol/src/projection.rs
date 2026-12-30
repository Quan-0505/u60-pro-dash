//! M5 v1. Only allowlisted observations reach a screen or browser.
use crate::policy::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Ok,
    Bad,
    #[default]
    Unknown,
}
impl From<bool> for Mark {
    fn from(ok: bool) -> Self {
        if ok { Self::Ok } else { Self::Bad }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    Wg,
    Ts,
    #[default]
    Unknown,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub path: Path,
    pub wg: Mark,
    pub ts: Mark,
    pub wg_at: Option<u64>,
    pub ts_at: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub flow: String,
    pub target: String,
    pub at: Option<u64>,
    pub progress_at: Option<u64>,
}
impl Default for Service {
    fn default() -> Self {
        Self {
            flow: "unknown".into(),
            target: "missing".into(),
            at: None,
            progress_at: None,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    pub version: u8,
    pub at: u64,
    pub tick: u64,
    pub core: Option<u64>,
    pub access: Option<u64>,
    pub routes: Option<u64>,
    pub heartbeat: Option<u64>,
    pub proxy: Option<u64>,
    pub capture: String,
    pub link: Mark,
    pub wan: Mark,
    pub dns: Mark,
    pub protected: bool,
    pub sites: [Site; 3],
    pub services: [Service; 3],
}
pub fn sample_time(x: &Value, at: u64, tick: u64, max: u64) -> Option<u64> {
    let t = n(&x["at"])?;
    let v = n(&x["tick"])?;
    (fresh(Some(t), at, max) && aligned(t, v, at, tick) && tick - v <= max).then_some(t)
}
fn mark(x: &Value) -> Mark {
    match x.as_str().unwrap_or("") {
        "ok" => Mark::Ok,
        "bad" => Mark::Bad,
        _ => Mark::Unknown,
    }
}
fn n(x: &Value) -> Option<u64> {
    x.as_u64().filter(|&v| v <= 9_007_199_254_740_991)
}
fn since(t: u64, x: &Value) -> Option<u64> {
    t.checked_sub(n(x)?)
}

impl Facts {
    /// Extract only public measurements. Private diagnostics and service results
    /// are checked separately by the publisher.
    pub fn from_observer(now: &Value, at: u64, tick: u64) -> Self {
        let mut f = Facts {
            at,
            tick,
            version: VERSION,
            capture: "missing".into(),
            ..Default::default()
        };
        let s = &now["sample"];
        let c = &s["core"];
        if let Some(t) =
            sample_time(s, at, tick, ROUTE_TTL).filter(|_| now["schema"] == OBSERVER_SCHEMA)
        {
            f.core = Some(t);
            f.access = since(t, &c["age"]);
            f.routes = since(t, &c["mesh_s"]);
            f.wan = mark(&c["wan"]);
            f.dns = mark(&c["dns"]);
            f.link = mark(&s["flow"]["link"]);
            f.protected = c["guards"] == GUARDS && c["layout"] == "ok";
            if let Some(list) = c["sites"].as_array().filter(|a| a.len() == 3) {
                for (i, r) in list.iter().enumerate() {
                    if r["verified"] != "ok" {
                        continue;
                    }
                    let path = match r["path"].as_str().unwrap_or("") {
                        "wg" => Path::Wg,
                        "ts" => Path::Ts,
                        _ => continue,
                    };
                    f.sites[i] = Site {
                        path,
                        wg: mark(&r["wg"]),
                        ts: mark(&r["ts"]),
                        wg_at: since(t, &r["wg_s"]),
                        ts_at: since(t, &r["ts_s"]),
                    };
                }
            }
        }
        f
    }
}

pub fn fresh(t: Option<u64>, at: u64, limit: u64) -> bool {
    t.and_then(|v| at.checked_sub(v))
        .is_some_and(|a| a <= limit)
}
pub fn aligned(t: u64, tick: u64, at: u64, uptime: u64) -> bool {
    at.checked_sub(t)
        .zip(uptime.checked_sub(tick))
        .is_some_and(|(a, b)| a.abs_diff(b) <= MAX_SKEW)
}
fn token<'a>(s: &str, allowed: &'a [&'a str], default: &'a str) -> &'a str {
    allowed.iter().copied().find(|v| *v == s).unwrap_or(default)
}
pub const FLOWS: &[&str] = &[
    "unknown", "idle", "quiet", "baseline", "progress", "new_rx", "reset",
];
pub const TARGETS: &[&str] = &[
    "missing",
    "expired",
    "invalid",
    "unverified",
    "expected",
    "auth_required",
    "web_response",
    "access",
    "rate_limit",
    "remote_error",
    "redirect",
    "other_response",
    "timeout",
    "connect_tls",
    "no_http",
];
pub fn apply_verified_mesh(
    f: &mut Facts,
    mesh: &Value,
    rules_ok: bool,
    at: u64,
    tick: u64,
) -> bool {
    if f.protected || !rules_ok {
        return false;
    }
    if mesh["version"].as_u64() != Some(MESH_VERSION) || mesh["guards"].as_u64() != Some(GUARDS) {
        return false;
    }
    let Some(m_tick) = mesh["tick"]
        .as_u64()
        .filter(|&mt| mt <= tick && tick - mt <= ROUTE_TTL)
    else {
        return false;
    };
    let Some(arr) = mesh["sites"].as_array() else {
        return false;
    };
    let Some(r_at) = at.checked_sub(tick - m_tick) else {
        return false;
    };
    let sampled = match mesh.get("sampled") {
        None | Some(Value::Null) => r_at,
        Some(value) => match value.as_u64() {
            Some(time) if fresh(Some(time), at, CORE_TTL) => time,
            _ => return false,
        },
    };
    let parse_mark = |v: &Value| match v.as_str() {
        Some("up" | "ok") => Mark::Ok,
        Some("down" | "bad") => Mark::Bad,
        _ => Mark::Unknown,
    };
    // Commit all three sites together. A partial refresh must not retain an older site.
    if arr.len() != 3 {
        return false;
    }
    let mut seen = [false; 3];
    let mut sites = [Site::default(); 3];
    for item in arr {
        let Some(site_no) = item["site"].as_u64() else {
            return false;
        };
        if !(3..=5).contains(&site_no) {
            return false;
        }
        let idx = (site_no - 3) as usize;
        if std::mem::replace(&mut seen[idx], true) {
            return false;
        }
        let path = match item["path"].as_str() {
            Some("wg") => Path::Wg,
            Some("ts") => Path::Ts,
            _ => Path::Unknown,
        };
        let wg = parse_mark(&item["wg"]);
        let ts = parse_mark(&item["ts"]);
        let probed = |age: &Value, mark: Mark| {
            if age.is_null() {
                (mark != Mark::Unknown).then_some(sampled)
            } else {
                sampled.checked_sub(age.as_u64()?)
            }
        };
        let wg_at = probed(&item["wg_age_s"], wg);
        let ts_at = probed(&item["ts_age_s"], ts);
        sites[idx] = Site {
            path,
            wg,
            ts,
            wg_at,
            ts_at,
        };
    }
    f.sites = sites;
    f.protected = true;
    f.routes = Some(f.core.map_or(r_at, |c| r_at.min(c)));
    true
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SiteView {
    pub site: u8,
    pub path: Path,
    pub wg: Mark,
    pub ts: Mark,
    pub current: bool,
    pub status: &'static str,
}

impl SiteView {
    fn new(site: u8, path: Path, wg: Mark, ts: Mark, recent: bool, guard: bool) -> Self {
        let bearing = if path == Path::Ts { ts } else { wg };
        let current = path != Path::Unknown && bearing == Mark::Ok;
        let status = if !recent {
            "stale"
        } else if !guard {
            "guard"
        } else if path == Path::Unknown {
            "unverified"
        } else if wg == Mark::Bad && ts == Mark::Bad {
            "both_failed"
        } else if bearing == Mark::Bad {
            "probe_failed"
        } else if !current {
            "stale"
        } else if path == Path::Ts {
            "backup"
        } else if ts == Mark::Bad {
            "standby_failed"
        } else if ts == Mark::Unknown {
            "standby_unknown"
        } else {
            "primary"
        };
        Self {
            site,
            path,
            wg,
            ts,
            current,
            status,
        }
    }
}

fn end(t: Option<u64>, ttl: u64) -> Option<u64> {
    t.and_then(|x| x.checked_add(ttl))
}
/// Return the unmodified public v1 shape plus a separate lease for browser-side expiry.
pub fn project(f: &Facts, at: u64, tick: u64, web: bool) -> Option<Value> {
    if f.version != VERSION
        || at > 9_007_199_254_740_991
        || !fresh(Some(f.at), at, FRAME_TTL)
        || !aligned(f.at, f.tick, at, tick)
        || tick - f.tick > FRAME_TTL
    {
        return None;
    }
    let core = f.core.filter(|&v| fresh(Some(v), at, CORE_TTL));
    let recent = fresh(core, at, ROUTE_TTL);
    let valid = |o: Option<u64>| {
        o.filter(|v| recent && core.is_some_and(|c| *v <= c) && fresh(Some(*v), at, ROUTE_TTL))
    };
    let access = valid(f.access);
    let routes = valid(f.routes);
    let mark = |v, b| if b { v } else { Mark::Unknown };
    let wan = mark(f.wan, access.is_some());
    let link = mark(f.link, recent);
    let dns = mark(f.dns, access.is_some());
    let connectivity = match (link, wan) {
        (Mark::Ok, Mark::Ok) => Mark::Ok,
        (Mark::Bad, _) | (_, Mark::Bad) => Mark::Bad,
        _ => Mark::Unknown,
    };
    let guard = routes.is_some() && f.protected;
    let mut ends = [[None; 2]; 3];
    let sites: [_; 3] = std::array::from_fn(|i| {
        let site = &f.sites[i];
        let path = if guard { site.path } else { Path::Unknown };
        let verified = path != Path::Unknown;
        let ts_ttl = if path == Path::Ts {
            ACTIVE_TS_TTL
        } else {
            STANDBY_TS_TTL
        };
        let wg = mark(site.wg, verified && fresh(site.wg_at, at, ROUTE_TTL));
        let ts = mark(site.ts, verified && fresh(site.ts_at, at, ts_ttl));
        ends[i] = [end(site.wg_at, ROUTE_TTL), end(site.ts_at, ts_ttl)];
        SiteView::new(i as u8 + 3, path, wg, ts, routes.is_some(), guard)
    });
    let journal = f.heartbeat.filter(|&v| fresh(Some(v), at, HEARTBEAT_TTL));
    let mut capture = if journal.is_none() {
        "missing"
    } else if f.proxy.is_some_and(|v| v > at) {
        "invalid"
    } else if f.proxy.is_some() && !fresh(f.proxy, at, PROXY_TTL) {
        "expired"
    } else {
        token(
            &f.capture,
            &[
                "invalid",
                "expired",
                "complete",
                "partial",
                "recovered",
                "missing",
            ],
            "invalid",
        )
    };
    let mut proxy = None;
    if matches!(capture, "complete" | "partial" | "recovered") {
        if f.proxy.is_some() {
            proxy = f.proxy
        } else {
            capture = "invalid"
        }
    }
    let mut model = json!({
        "schema": VIEW_SCHEMA, "version": VERSION, "surface": if web { "web" } else { "screen" },
        "at": at,
        "sampled": {
            "core": core, "access": access, "routes": routes, "peer": null, "proxy": proxy,
            "journal": journal.map(|_| f.at), "history": null
        },
        "permissions": {
            "read": true, "history": false, "local": false, "audit": false, "usage": false,
            "probe": "denied", "restrict": false, "changeRoute": false, "selectProxy": false,
            "changeKeepalive": false, "restart": false
        },
        "access": connectivity, "dns": dns, "capture": capture, "protected": guard, "sites": sites
    });
    if !web {
        return Some(model);
    }

    let mut rows = Vec::with_capacity(f.services.len());
    let mut mixed_ends = Vec::with_capacity(f.services.len());
    for (key, s) in ["ai", "general", "tg"].into_iter().zip(&f.services) {
        let flow = if proxy.is_some() {
            token(&s.flow, FLOWS, "unknown")
        } else {
            "unknown"
        };
        let time =
            s.at.filter(|&v| core.is_some() && fresh(Some(v), at, TARGET_TTL));
        let target = if core.is_none() {
            "missing"
        } else if s.at.is_some() && time.is_none() {
            "expired"
        } else {
            token(&s.target, TARGETS, "invalid")
        };
        let progress = fresh(s.progress_at, at, PROGRESS_TTL);
        let signal = progress
            || matches!(flow, "progress" | "new_rx")
                && time
                    .zip(proxy)
                    .is_some_and(|(a, b)| a.abs_diff(b) <= PROGRESS_TTL);
        let mixed = matches!(target, "connect_tls" | "timeout" | "no_http") && signal;
        mixed_ends.push(if progress {
            end(s.progress_at, PROGRESS_TTL)
        } else {
            end(proxy, PROXY_TTL)
        });
        rows.push(json!({"key": key, "flow": flow, "target": target, "at": time, "mixed": mixed}));
    }
    model["services"] = Value::Array(rows);
    Some(json!({
        "view": model,
        "until": { "sites": ends, "heartbeat": end(journal, HEARTBEAT_TTL), "mixed": mixed_ends }
    }))
}
