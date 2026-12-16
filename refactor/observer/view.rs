//! Shared projection for the screen, console and offline parity tests.
//! No RPC, credentials, actions or deserialization of arbitrary display strings.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    time::{SystemTime, UNIX_EPOCH},
};

#[path="review.rs"]
pub mod review;
pub const RUN: &str = "/tmp/u60-m2";
pub const FRAME: &str = "/tmp/u60-m2/m5.json";
pub fn clock() -> Option<(u64, u64)> {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) } != 0 {
        return None;
    }
    Some((at, t.tv_sec.try_into().ok()?))
}
pub fn directory(path: &str, gid: u32, mode: u32) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && m.uid() == 0 && m.gid() == gid && m.mode() & 0o7777 == mode)
}
pub fn read(path: &str, gid: u32, mode: u32, cap: u64) -> Option<Vec<u8>> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != 0
        || m.gid() != gid
        || m.mode() & 0o7777 != mode
        || m.len() == 0
        || m.len() > cap
    {
        return None;
    }
    let mut b = vec![];
    f.take(cap + 1).read_to_end(&mut b).ok()?;
    (b.len() == m.len() as usize).then_some(b)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Ok,
    Bad,
    #[default]
    Unknown,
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
pub fn fresh(t: Option<u64>, at: u64, limit: u64) -> bool {
    t.and_then(|v| at.checked_sub(v))
        .is_some_and(|a| a <= limit)
}
pub fn aligned(t: u64, tick: u64, at: u64, uptime: u64) -> bool {
    at.checked_sub(t)
        .zip(uptime.checked_sub(tick))
        .is_some_and(|(a, b)| a.abs_diff(b) <= 3)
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
pub fn live(web: bool) -> Option<Value> {
    if !directory(RUN, 61060, 0o710) {
        return None;
    }
    let f: Facts = serde_json::from_slice(&read(FRAME, 61060, 0o640, 8192)?).ok()?;
    let (at, tick) = clock()?;
    let mut base=project(&f,at,tick,web)?;
    if let Some(r)=review::read_frame().filter(|q|Some(q.core)==f.core){
        if web {base["review"]=serde_json::to_value(r).ok()?;}
        else if let Some(s)=review::screen(&r,&base){base["review"]=s;}
    }
    Some(base)
}
fn end(t: Option<u64>, ttl: u64) -> Option<u64> {
    t.and_then(|x| x.checked_add(ttl))
}
/// Return the unmodified public v1 shape plus a separate lease for browser-side expiry.
pub fn project(f: &Facts, at: u64, tick: u64, web: bool) -> Option<Value> {
    if f.version != 1
        || !fresh(Some(f.at), at, 6)
        || !aligned(f.at, f.tick, at, tick)
        || tick - f.tick > 6
    {
        return None;
    }
    let core = f.core.filter(|&v| fresh(Some(v), at, 30));
    let recent = fresh(core, at, 25);
    let valid = |o: Option<u64>| {
        o.filter(|v| recent && core.is_some_and(|c| *v <= c) && fresh(Some(*v), at, 25))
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
    let mut ends = Vec::new();
    let sites:Vec<_>=f.sites.iter().enumerate().map(|(i,s)|{
        let path=if guard{s.path}else{Path::Unknown};
        let verified=path!=Path::Unknown;
        let ts_ttl=if path==Path::Ts{35}else{300};
        let wg=mark(s.wg,verified&&fresh(s.wg_at,at,25));
        let ts=mark(s.ts,verified&&fresh(s.ts_at,at,ts_ttl));
        let bearing=if path==Path::Ts{ts}else{wg};
        let status=if routes.is_none(){"stale"}else if !guard{"guard"}else if !verified{"unverified"}
            else if wg==Mark::Bad&&ts==Mark::Bad{"both_failed"}else if bearing==Mark::Bad{"probe_failed"}
            else if bearing!=Mark::Ok{"stale"}else if path==Path::Ts{"backup"}else if ts==Mark::Bad{"standby_failed"}
            else if ts==Mark::Unknown{"standby_unknown"}else{"primary"};
        ends.push(json!([end(s.wg_at,25),end(s.ts_at,ts_ttl)]));
        json!({"site":i+3,"path":path,"wg":wg,"ts":ts,"current":verified&&bearing==Mark::Ok,"status":status})
    }).collect();
    let journal = f.heartbeat.filter(|&v| fresh(Some(v), at, 18));
    let mut capture = if journal.is_none() {
        "missing"
    } else if f.proxy.is_some_and(|v| v > at) {
        "invalid"
    } else if f.proxy.is_some() && !fresh(f.proxy, at, 95) {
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
        "schema":5,"version":1,"surface":if web{"web"}else{"screen"},"at":at,
        "sampled":{"core":core,"access":access,"routes":routes,"peer":null,"proxy":proxy,
            "journal":journal.map(|_|f.at),"history":null},
        "permissions":{"read":true,"history":false,"local":false,"audit":false,"usage":false,
            "probe":"denied","restrict":false,"changeRoute":false,"selectProxy":false,
            "changeKeepalive":false,"restart":false},
        "access":connectivity,"dns":dns,"capture":capture,"protected":guard,"sites":sites
    });
    if web {
        let mut mixed_ends = Vec::new();
        let rows:Vec<_>=f.services.iter().enumerate().map(|(i,s)|{
            let flow=if proxy.is_some(){token(&s.flow,FLOWS,"unknown")}else{"unknown"};
            let tp=if core.is_none(){"missing"}else if s.at.is_some()&&!fresh(s.at,at,300){"expired"}
                else{token(&s.target,TARGETS,"invalid")};
            let time=s.at.filter(|&v|core.is_some()&&fresh(Some(v),at,300));
            let signal=fresh(s.progress_at,at,90)||
                matches!(flow,"progress"|"new_rx")&&time.zip(proxy).is_some_and(|(a,b)|a.abs_diff(b)<=90);
            let mixed=matches!(tp,"connect_tls"|"timeout"|"no_http")&&signal;
            mixed_ends.push(if fresh(s.progress_at,at,90){end(s.progress_at,90)}else{end(proxy,95)});
            json!({"key":(["ai","general","tg"][i]),"flow":flow,"target":tp,"at":time,"mixed":mixed})
        }).collect();
        model["services"] = Value::Array(rows);
        return Some(
            json!({"view":model,"until":{"sites":ends,"heartbeat":end(journal,18),"mixed":mixed_ends}}),
        );
    }
    Some(model)
}
