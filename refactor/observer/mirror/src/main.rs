//! M5 projection worker. Read three bounded, private files. Atomically export only
//! the fields in the two public surface models, never the original objects.
#[path = "../../view.rs"]
mod view;
use core_protocol::{history, observer as model};
#[allow(dead_code,unused_imports)] mod ledger;
mod archive;
mod count;
mod routes;
mod worker;
type R<T>=Result<T,&'static str>;
fn within(now:u64,t:u64,limit:u64)->bool{t>0&&now>=t&&now-t<=limit}
fn digest(buf:&[u8])->String{use sha2::{Digest,Sha256};format!("{:x}",Sha256::digest(buf))}
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    time::Duration,
};
use view::*;
use core_protocol::projection::sample_time as time;

const M4: &str = "/tmp/u60-m4";
const M42: &str = "/tmp/u60-m42";
fn private(parent: &str, file: &str) -> Value {
    if !directory(parent, 0, 0o700) {
        return Value::Null;
    }
    read(&format!("{parent}/{file}"), 0, 0o600, 32768)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn n(x: &Value) -> Option<u64> {
    x.as_u64().filter(|&v| v <= 9_007_199_254_740_991)
}
fn word(x: &Value) -> &str {
    x.as_str().unwrap_or("")
}
fn token(x: &Value) -> bool {
    let s = word(x);
    !s.is_empty()
        && s.len() <= 24
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn observed(x: &Value, ver: u64, at: u64, tick: u64, max: u64) -> Option<u64> {
    if n(&x["schema"])? != ver {
        return None;
    }
    time(x, at, tick, max)
}
fn since(t: u64, x: &Value) -> Option<u64> {
    t.checked_sub(n(x)?)
}
fn service(r: &Value, comp: &str, elapsed: Option<u64>) -> &'static str {
    let mode = word(&r["mode"]);
    let Some(active) = n(&r["active"]) else {
        return "unknown";
    };
    if active == 0 {
        return if mode == "idle"
            && ["paired", "progress", "new_rx", "reset"]
                .iter()
                .all(|&k| r[k].is_null() || n(&r[k]) == Some(0))
        {
            "idle"
        } else {
            "unknown"
        };
    }
    if mode == "baseline" && comp == "baseline" {
        return "baseline";
    }
    if comp != "paired" || !matches!(elapsed, Some(1..=95)) {
        return "unknown";
    }
    let [Some(paired), Some(progress), Some(new), Some(reset)] =
        ["paired", "progress", "new_rx", "reset"].map(|k| n(&r[k]))
    else {
        return "unknown";
    };
    if progress + reset > paired || paired + new > active {
        return "unknown";
    }
    let want = if progress > 0 {
        "progress"
    } else if new > 0 {
        "new_rx"
    } else if reset > 0 {
        "reset"
    } else {
        "quiet"
    };
    if mode == want {
        want
    } else {
        "unknown"
    }
}
fn capture(f: &mut Facts, p: &Value) -> Option<()> {
    let epoch = n(&p["at"])?;
    if !aligned(epoch, n(&p["tick"])?, f.at, f.tick) || p["schema"] != 11 {
        return None;
    }
    if f.at - epoch > 95 {
        f.capture = "expired".into();
        return Some(());
    }
    let [Some(seq), Some(_), Some(fails), Some(recovered), Some(retry)] =
        ["seq", "elapsed_ms", "failures", "recovered", "retry_count"].map(|k| n(&p[k]))
    else {
        return None;
    };
    if fails > seq || recovered > retry {
        return None;
    }
    let mut missing = 0;
    let mut retries = 0;
    let mut comparable = true;
    for k in ["config", "proxies", "providers", "rules", "connections"] {
        let r = &p["sources"][k];
        if !token(&r["result"]) || !token(&r["first"]) {
            return None;
        }
        let ok = r["result"] == "ok";
        let re = r["retry"].as_bool()?;
        let http = n(&r["http"])?;
        n(&r["ms"])?;
        n(&r["last_good"])?;
        if !re && r["result"] != r["first"]
            || re && r["first"] == "ok"
            || ok && http != if k == "config" { 0 } else { 200 }
        {
            return None;
        }
        if re {
            retries += 1
        }
        if !ok {
            missing += 1;
            if k != "providers" {
                comparable = false
            }
        }
    }
    let reason = word(&p["reason"]);
    let mapped = p["controller"] == "available"
        && p["mapped_missing"] == 0
        && !matches!(reason, "roles" | "mapping");
    let complete = p["state"] == "ok" && missing == 0 && mapped && reason == "none";
    if retries > 1
        || p["state"] == "ok" && !complete
        || !matches!(word(&p["state"]), "ok" | "partial" | "error")
    {
        return None;
    }
    comparable &= mapped && matches!(reason, "none" | "providers");
    let mut codes = ["unknown"; 3];
    for (i, k) in ["ai", "general", "tg"].iter().enumerate() {
        let r = &p["roles"][*k];
        if !token(&r["mode"])
            || !["active", "paired", "progress", "new_rx"]
                .iter()
                .all(|&a| r.get(a).is_some_and(|x| x.is_null() || n(x).is_some()))
        {
            return None;
        }
        if comparable {
            codes[i] = service(r, word(&p["comparison"]), n(&p["elapsed_s"]))
        }
    }
    f.proxy = Some(epoch);
    f.capture = if complete {
        if retries == 1 {
            "recovered"
        } else {
            "complete"
        }
    } else {
        "partial"
    }
    .into();
    for (i, c) in codes.iter().enumerate() {
        f.services[i].flow = (*c).into()
    }
    Some(())
}
fn http(i: usize, h: u64) -> &'static str {
    match (i, h) {
        (0, 401) => "auth_required",
        (1, 204) => "expected",
        (2, 200) => "web_response",
        (_, 401 | 403 | 451) => "access",
        (_, 429) => "rate_limit",
        (_, 300..=399) => "redirect",
        (_, 500..=599) => "remote_error",
        (_, 100..=599) => "other_response",
        _ => "invalid",
    }
}
fn target(s: &mut Service, i: usize, r: &Value, b: &Value, bt: u64, at: u64) {
    s.target = "invalid".into();
    if !r.is_object()
        || !["http", "ms", "active", "progress_s"]
            .iter()
            .all(|&k| r.get(k).is_some())
        || !r["active"].is_null() && !matches!(n(&r["active"]), Some(0..=4096))
        || !r["progress_s"].is_null() && !matches!(n(&r["progress_s"]), Some(0..=90))
    {
        return;
    }
    let code = word(&r["result"]);
    if code == "unverified" && r["http"].is_null() && r["ms"].is_null() {
        s.target = "unverified".into();
        return;
    }
    let Some(t) = since(bt, &b["age"]) else {
        return;
    };
    if !matches!(n(&r["ms"]), Some(0..=30000)) {
        return;
    }
    if !fresh(Some(t), at, 300) {
        s.target = "expired".into();
        return;
    }
    if !(r["http"].is_null() && matches!(code, "timeout" | "connect_tls" | "no_http")
        || n(&r["http"]).is_some_and(|v| code != "invalid" && http(i, v) == code))
    {
        return;
    }
    s.target = code.to_owned();
    s.at = Some(t);
    s.progress_at = since(bt, &r["progress_s"]);
}
fn business(f: &mut Facts, b: &Value, st: u64, tick: u64) {
    if b.is_null() {
        return;
    }
    for s in &mut f.services {
        s.target = "invalid".into()
    }
    let (Some(bt), Some(bk), Some(rows)) = (n(&b["at"]), n(&b["tick"]), b["rows"].as_array())
    else {
        return;
    };
    if rows.len() != 3
        || !aligned(bt, bk, st, tick)
        || !b["age"].is_null() && n(&b["age"]).is_none()
    {
        return;
    }
    for (i, r) in rows.iter().enumerate() {
        if f.at - bt > 300 {
            f.services[i].target = "expired".into()
        } else {
            target(&mut f.services[i], i, r, b, bt, f.at)
        }
    }
}
fn collect(now: &Value, h: &Value, p: &Value, at: u64, tick: u64) -> Facts {
    let mut f = Facts::from_observer(now, at, tick);
    if let Some(t) = f.core {
        let s = &now["sample"];
        business(&mut f, &s["business"], t, n(&s["tick"]).unwrap_or_default());
    }
    f.heartbeat = observed(h, 42, at, tick, core_protocol::policy::HEARTBEAT_TTL).filter(|_| {
        h["bad"]
            .as_array()
            .is_some_and(|a| a.iter().all(token) && h["ok"].as_bool() == Some(a.is_empty()))
            && n(&h["stored"])
                .zip(n(&h["serial"]))
                .is_some_and(|(a, b)| a <= b)
            && n(&h["checkpoint"]).is_some()
            && h["archive"].is_boolean()
    });
    if f.heartbeat.is_some() && !p.is_null() && capture(&mut f, p).is_none() {
        f.capture = "invalid".into()
    }
    f
}
fn sample() -> Option<Facts> {
    let a = private(M4, "now.json");
    let h = private(M42, "heartbeat.json");
    let p = private(M42, "proxy.json");
    let (at, tick) = clock()?;
    Some(collect(&a, &h, &p, at, tick))
}
fn owned() -> bool {
    directory(RUN, 61060, 0o710)
}
fn lock() -> io::Result<fs::File> {
    let l = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open("/tmp/u60-m2/m5.lock")?;
    let m = l.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != 0
        || m.mode() & 0o7777 != 0o600
        || unsafe { libc::flock(l.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0
    {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    Ok(l)
}
fn publish_to<T:serde::Serialize>(v:&T,path:&str,tick:u64,cap:u64)->io::Result<()>{
    if !owned() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let tmp = format!("{path}.{}.{tick}",std::process::id());
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&tmp)?;
    let result = (|| {
        let bytes = serde_json::to_vec(v)?;
        if bytes.len() as u64 > cap {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.write_all(&bytes)?;
        if unsafe {
            libc::fchown(file.as_raw_fd(), 0, 61060) != 0
                || libc::fchmod(file.as_raw_fd(), 0o640) != 0
        } {
            return Err(io::Error::last_os_error());
        }
        fs::rename(&tmp,path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn main() -> io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--publish") if unsafe { libc::geteuid() } == 0 => {
            unsafe {
                libc::umask(0o077);
                libc::nice(12);
            }
            while !owned() {
                std::thread::sleep(Duration::from_secs(2))
            }
            let _l = lock()?;
            let mut reviewer=worker::Engine::default();
            loop {
                let v = sample().ok_or(io::ErrorKind::InvalidData)?;
                publish_to(&v,FRAME,v.tick,8192)?;
                reviewer.update(&v);
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        Some("--check") | Some("--shadow") => {
            let v = if std::env::args().nth(1).as_deref() == Some("--check") {
                live(true)
            } else {
                sample().and_then(|f| project(&f, f.at, f.tick, true))
            };
            let v = v.ok_or(io::ErrorKind::InvalidData)?;
            println!("{}", v["view"]);
            Ok(())
        }
        Some("--bench") => worker::bench(),
        Some("--review") => {
            let f=sample().ok_or(io::ErrorKind::InvalidData)?;
            let v=worker::make(&mut archive::Archive::default(),&f).ok_or(io::ErrorKind::InvalidData)?;
            println!("{}",serde_json::to_string(&v)?);Ok(())
        }
        Some("--published") => {
            let v=review::read_frame().ok_or(io::ErrorKind::InvalidData)?;
            println!("{}",serde_json::to_string(&v)?);Ok(())
        }
        Some("--offline") => {
            let mut input = String::new();
            io::stdin().take(4_194_305).read_to_string(&mut input)?;
            if input.len() > 4_194_304 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            for line in input.lines() {
                let v: Value = serde_json::from_str(line)?;
                let f = collect(
                    &v["now"],
                    &v["health"],
                    &v["proxy"],
                    n(&v["at"]).unwrap_or(0),
                    n(&v["tick"]).unwrap_or(0),
                );
                let at = n(&v["read_at"]).unwrap_or(f.at);
                let tick = n(&v["read_tick"]).unwrap_or(f.tick);
                println!(
                    "{}",
                    serde_json::json!({"screen":project(&f,at,tick,false),"web":project(&f,at,tick,true),"frame":f})
                );
            }
            Ok(())
        }
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn observed_paths() -> Value {
        let site = serde_json::json!({"path":"wg","verified":"ok","wg":"ok","wg_s":0,"ts":"ok","ts_s":35});
        serde_json::json!({
            "schema":4, "sample":{"at":600,"tick":100,"flow":{"link":"ok"},
            "core":{"age":1,"mesh_s":0,"layout":"ok","guards":9,"wan":"ok","dns":"ok",
                "sites":[site,site,site]}}
        })
    }
    #[test]
    fn publication_roundtrip_keeps_only_public_routes() {
        let mut raw = observed_paths();
        raw["sample"]["owner"] = Value::from("private-marker");
        let f = collect(&raw, &Value::Null, &Value::Null, 600, 100);
        let bytes = serde_json::to_vec(&f).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("private-marker"));
        let read: Facts = serde_json::from_slice(&bytes).unwrap();
        let screen = project(&read, 600, 100, false).unwrap();
        let web = project(&read, 600, 100, true).unwrap();
        assert_eq!(screen["sites"], web["view"]["sites"]);
        assert_eq!(screen["sites"][0]["status"], "primary");
        assert!(screen.get("services").is_none());
    }
    #[test]
    fn observation_clocks_cannot_revive_a_stale_site() {
        for (at, tick) in [(626,126), (600,104), (599,100), (601,99)] {
            let f = collect(&observed_paths(), &Value::Null, &Value::Null, at, tick);
            let view = project(&f, at, tick, false).unwrap();
            assert_eq!(view["sites"][0]["status"], "stale");
            assert_eq!(view["protected"], false);
        }
    }
    #[test]
    fn partial_mesh_does_not_confirm_other_sites() {
        let mut raw = observed_paths();
        raw["sample"]["core"]["sites"].as_array_mut().unwrap().pop();
        let f = collect(&raw, &Value::Null, &Value::Null, 600, 100);
        let view = project(&f, 600, 100, false).unwrap();
        for site in view["sites"].as_array().unwrap() {
            assert_eq!(site["status"], "unverified");
            assert_eq!(site["current"], false);
        }
    }
    #[test]
    fn racy_or_expired() {
        let f = Facts {
            version: 1,
            at: 100,
            tick: 90,
            ..Default::default()
        };
        for (t, k) in [(99, 91), (107, 97), (100, 89), (102, 96)] {
            assert!(project(&f, t, k, true).is_none());
        }
        assert!(project(&f, 105, 95, true).is_some());
    }
    #[test]
    fn no_clock_wrap() {
        assert_eq!(since(2, &Value::from(4)), None);
        assert!(!aligned(3, 91, 4, 2));
        assert!(!fresh(Some(u64::MAX), 1, 25));
    }
    #[test]
    fn cannot_reflect() {
        let mut f = Facts {
            version: 1,
            at: 100,
            tick: 10,
            heartbeat: Some(98),
            proxy: Some(94),
            capture: "do_not_copy".into(),
            ..Default::default()
        };
        f.services[0].target = "do_not_copy".into();
        f.services[0].flow = "do_not_copy".into();
        assert!(!project(&f, 101, 11, true)
            .unwrap()
            .to_string()
            .contains("do_not_copy"));
        assert!(project(&f, 101, 11, false)
            .unwrap()
            .get("services")
            .is_none());
    }
}
