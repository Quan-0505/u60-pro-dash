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
pub const MESH: &str = "/tmp/u60-m2/mesh.json";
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
fn ip_rules_verified(tick: u64) -> bool {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<(u64, bool)>> = OnceLock::new();
    let mtx = CACHE.get_or_init(|| Mutex::new((0, false)));
    if let Ok(guard) = mtx.lock()
        && guard.0 > 0
        && tick >= guard.0
        && tick - guard.0 <= 10
    {
        return guard.1;
    }
    let ok = netlink_ipv4_rules_ok();
    if let Ok(mut guard) = mtx.lock() {
        *guard = (tick.max(1), ok);
    }
    ok
}

pub fn parse_netlink_rules(buf: &[u8], mask: &mut u8) -> bool {
    let mut off = 0usize;
    while off + 16 <= buf.len() {
        let nlmsg_len = u32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as usize;
        if nlmsg_len < 16 || off + nlmsg_len > buf.len() {
            return true;
        }
        let nlmsg_type = u16::from_ne_bytes([buf[off + 4], buf[off + 5]]);
        if nlmsg_type == 3 || nlmsg_type == 2 {
            return true;
        }
        if nlmsg_type == 32 && nlmsg_len >= 28 {
            let hdr = &buf[off + 16..off + 28];
            let family = hdr[0];
            let dst_len = hdr[1];
            let mut table = hdr[4] as u32;
            let action = hdr[7];
            if family == 2 {
                let mut prio = 0u32;
                let mut dst = [0u8; 4];
                let mut has_dst = false;
                let mut aoff = off + 28;
                let end = off + nlmsg_len;
                while aoff + 4 <= end {
                    let rta_len = u16::from_ne_bytes([buf[aoff], buf[aoff + 1]]) as usize;
                    let rta_type = u16::from_ne_bytes([buf[aoff + 2], buf[aoff + 3]]) & 0x3fff;
                    if rta_len < 4 || aoff + rta_len > end {
                        break;
                    }
                    let payload = &buf[aoff + 4..aoff + rta_len];
                    match rta_type {
                        1 if payload.len() >= 4 => {
                            dst.copy_from_slice(&payload[..4]);
                            has_dst = true;
                        }
                        6 if payload.len() >= 4 => {
                            prio = u32::from_ne_bytes([payload[0], payload[1], payload[2], payload[3]]);
                        }
                        15 if payload.len() >= 4 => {
                            table = u32::from_ne_bytes([payload[0], payload[1], payload[2], payload[3]]);
                        }
                        _ => {}
                    }
                    let step = (rta_len + 3) & !3;
                    if step == 0 {
                        break;
                    }
                    aoff += step;
                }
                if has_dst {
                    match (prio, dst_len, dst, action, table) {
                        (5103, 24, [192, 168, 3, 0], 1, 254) => *mask |= 1 << 0,
                        (5104, 24, [192, 168, 4, 0], 1, 254) => *mask |= 1 << 1,
                        (5105, 24, [192, 168, 5, 0], 1, 254) => *mask |= 1 << 2,
                        (5113, 24, [192, 168, 3, 0], 7, _) => *mask |= 1 << 3,
                        (5114, 24, [192, 168, 4, 0], 7, _) => *mask |= 1 << 4,
                        (5115, 24, [192, 168, 5, 0], 7, _) => *mask |= 1 << 5,
                        (5120, 16, [192, 168, 0, 0], 1, 254) => *mask |= 1 << 6,
                        _ => {}
                    }
                }
            }
        }
        let step = (nlmsg_len + 3) & !3;
        if step == 0 {
            break;
        }
        off += step;
    }
    false
}

fn netlink_ipv4_rules_ok() -> bool {
    struct Fd(libc::c_int);
    impl Drop for Fd {
        fn drop(&mut self) {
            if self.0 >= 0 {
                unsafe {
                    libc::close(self.0);
                }
            }
        }
    }
    let raw_fd = unsafe { libc::socket(16, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 0) };
    if raw_fd < 0 {
        return false;
    }
    let fd = Fd(raw_fd);
    let tv = libc::timeval {
        tv_sec: 0,
        tv_usec: 200_000,
    };
    unsafe {
        let _ = libc::setsockopt(
            fd.0,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&tv as *const libc::timeval).cast(),
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
        let _ = libc::setsockopt(
            fd.0,
            libc::SOL_SOCKET,
            libc::SO_SNDTIMEO,
            (&tv as *const libc::timeval).cast(),
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
    }
    let mut req = [0u8; 28];
    req[0..4].copy_from_slice(&28u32.to_ne_bytes());
    req[4..6].copy_from_slice(&34u16.to_ne_bytes());
    req[6..8].copy_from_slice(&0x0301u16.to_ne_bytes());
    req[8..12].copy_from_slice(&1u32.to_ne_bytes());
    req[16] = 2;
    let sent = unsafe { libc::send(fd.0, req.as_ptr().cast(), req.len(), 0) };
    if sent != req.len() as isize {
        return false;
    }
    let mut mask = 0u8;
    let mut buf = [0u8; 8192];
    for _ in 0..24 {
        let n = unsafe { libc::recv(fd.0, buf.as_mut_ptr().cast(), buf.len(), 0) };
        if n <= 0 {
            break;
        }
        if parse_netlink_rules(&buf[..n as usize], &mut mask) {
            break;
        }
    }
    mask == 0x7f
}

pub fn check_policy_rules(txt: &str) -> bool {
    let has = |prio: &str, sub: &str, act: &str| {
        txt.lines()
            .any(|l| l.contains(prio) && l.contains(sub) && l.contains(act))
    };
    has("5103:", "192.168.3.0/24", "lookup main")
        && has("5104:", "192.168.4.0/24", "lookup main")
        && has("5105:", "192.168.5.0/24", "lookup main")
        && has("5113:", "192.168.3.0/24", "unreachable")
        && has("5114:", "192.168.4.0/24", "unreachable")
        && has("5115:", "192.168.5.0/24", "unreachable")
        && has("5120:", "192.168.0.0/16", "lookup main")
}

pub fn apply_verified_mesh(f: &mut Facts, mesh: &Value, rules_ok: bool, at: u64, tick: u64) -> bool {
    if f.protected || !rules_ok {
        return false;
    }
    if mesh["version"].as_u64() != Some(3) || mesh["guards"].as_u64() != Some(9) {
        return false;
    }
    let Some(m_tick) = mesh["tick"].as_u64().filter(|&mt| mt <= tick && tick - mt <= 25) else {
        return false;
    };
    let Some(arr) = mesh["sites"].as_array() else {
        return false;
    };
    let r_at = at.saturating_sub(tick - m_tick);
    let sampled = mesh["sampled"]
        .as_u64()
        .filter(|&s| s <= at && at - s <= 30)
        .unwrap_or(r_at);
    let parse_mark = |v: &Value| match v.as_str() {
        Some("up" | "ok") => Mark::Ok,
        Some("down" | "bad") => Mark::Bad,
        _ => Mark::Unknown,
    };
    let mut filled = 0usize;
    for item in arr {
        let Some(site_no) = item["site"].as_u64() else {
            continue;
        };
        if !(3..=5).contains(&site_no) {
            continue;
        }
        let idx = (site_no - 3) as usize;
        let path = match item["path"].as_str() {
            Some("wg") => Path::Wg,
            Some("ts") => Path::Ts,
            _ => Path::Unknown,
        };
        let wg = parse_mark(&item["wg"]);
        let ts = parse_mark(&item["ts"]);
        let wg_at = item["wg_age_s"]
            .as_u64()
            .map(|age| sampled.saturating_sub(age))
            .or_else(|| (wg != Mark::Unknown).then_some(sampled));
        let ts_at = item["ts_age_s"]
            .as_u64()
            .map(|age| sampled.saturating_sub(age))
            .or_else(|| (ts != Mark::Unknown).then_some(sampled));
        f.sites[idx] = Site {
            path,
            wg,
            ts,
            wg_at,
            ts_at,
        };
        filled += 1;
    }
    if filled < 3 {
        return false;
    }
    f.protected = true;
    f.routes = Some(f.core.map_or(r_at, |c| r_at.min(c)));
    true
}

pub fn live(web: bool) -> Option<Value> {
    if !directory(RUN, 61060, 0o710) {
        return None;
    }
    let mut f: Facts = serde_json::from_slice(&read(FRAME, 61060, 0o640, 8192)?).ok()?;
    let (at, tick) = clock()?;
    if !f.protected
        && let Some(raw) = read(MESH, 61060, 0o640, 8192)
        && let Ok(mesh) = serde_json::from_slice::<Value>(&raw)
    {
        let _ = apply_verified_mesh(&mut f, &mesh, ip_rules_verified(tick), at, tick);
    }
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
