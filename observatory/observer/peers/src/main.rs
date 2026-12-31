//! U60 M4.1. The observer only reads public counters. A separate, optional
//! worker can update the two mobile peers' keepalive intervals and nothing else.
mod input;
mod keepalive;
mod policy;
#[cfg(test)]
mod tests;
use input::{capture, enabled, Snapshot};
use policy::{Engine, Event, Now, IDLE, LIMIT, ONLINE, PERIOD, RETENTION};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
const ROOT: &str = "/data/u60-m41";
const TMP: &str = "/tmp/u60-m41";
const NOW: &str = "/tmp/u60-m41/now.json";
const EVENTS: &str = "/tmp/u60-m41/events.json";
const CONTROL: &str = "/tmp/u60-m41/control.json";
const DISK: &str = "archive/events.json";
type R<T> = Result<T, &'static str>;
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stopped(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
fn stop() -> bool {
    STOP.load(Ordering::Relaxed)
}
fn wait(start: Instant, seconds: u64) {
    let d = Duration::from_secs(seconds);
    while !stop() && start.elapsed() < d {
        std::thread::sleep((d.saturating_sub(start.elapsed())).min(Duration::from_millis(250)))
    }
}
fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn wall() -> R<u64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "time")?
        .as_secs();
    if now < 1735689600 {
        return Err("unset time");
    }
    Ok(now)
}
fn tick() -> R<u64> {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) } != 0 || t.tv_sec < 0 {
        return Err("clock");
    }
    Ok(t.tv_sec as u64)
}
fn bytes(path: &str, limit: u64) -> R<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "read")?;
    let m = f.metadata().map_err(|_| "stat")?;
    if !m.is_file()
        || (m.len() > limit && !path.starts_with("/sys/") && !path.starts_with("/proc/"))
    {
        return Err("type or size");
    }
    let mut v = Vec::with_capacity(m.len().min(limit) as usize);
    f.take(limit + 1)
        .read_to_end(&mut v)
        .map_err(|_| "short read")?;
    if v.len() as u64 > limit {
        return Err("large file");
    }
    Ok(v)
}
fn read(p: &str, n: u64) -> R<String> {
    String::from_utf8(bytes(p, n)?).map_err(|_| "encoding")
}
fn hash_file(p: &str, n: u64) -> R<String> {
    Ok(sha(&bytes(p, n)?))
}
fn safe_dir(p: &str) -> R<()> {
    let m = fs::symlink_metadata(p).map_err(|_| "dir")?;
    if !m.is_dir()
        || m.uid() != 0
        || m.gid() != 0
        || m.mode() & 0o7777 != 0o700
        || fs::canonicalize(p).map_err(|_| "path")? != std::path::Path::new(p)
    {
        return Err("private directory");
    }
    Ok(())
}
fn write_json<T: Serialize>(path: &str, x: &T, durable: bool) -> R<()> {
    let tmp = format!("{path}.pending");
    let mut f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&tmp)
        .map_err(|_| "stage")?;
    let m = f.metadata().map_err(|_| "stage type")?;
    if !m.is_file() || m.uid() != 0 || m.nlink() != 1 || m.mode() & 0o777 != 0o600 {
        return Err("stage ownership");
    }
    serde_json::to_writer(&mut f, x).map_err(|_| "publish")?;
    if durable {
        f.sync_all().map_err(|_| "sync")?
    }
    fs::rename(tmp, path).map_err(|_| "rename")?;
    if durable {
        File::open("archive")
            .and_then(|a| a.sync_all())
            .map_err(|_| "sync archive")?
    }
    Ok(())
}
fn read_json<T: DeserializeOwned>(path: &str) -> R<T> {
    serde_json::from_slice(&bytes(path, 1048576)?).map_err(|_| "json")
}
fn lock(name: &str) -> R<File> {
    let path = format!("{TMP}/{name}.lock");
    let f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|_| "lock")?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("occupied");
    }
    Ok(f)
}
fn identity() -> R<()> {
    if unsafe { libc::geteuid() } != 0
        || std::env::consts::ARCH != "aarch64"
        || read("/proc/sys/kernel/hostname", 128)?.trim() != "ZTE-U60Pro"
        || !read("/proc/device-tree/model", 512)?.contains("SDXPINN IDP MBB")
    {
        return Err("identity");
    }
    std::env::set_current_dir(ROOT).map_err(|_| "root")?;
    for p in [ROOT, TMP, "/data/u60-m41/backup", "/data/u60-m41/archive"] {
        safe_dir(p)?
    }
    if hash_file("backup/SHA256SUMS", 8192)? != input::BACKUP {
        return Err("backup seal");
    }
    let manifest = read("backup/SHA256SUMS", 8192)?;
    for name in ["allowed", "restore", "wg-u60-f50"] {
        let digest = hash_file(&format!("backup/{name}"), 4096)?;
        if !manifest.lines().any(|l| l == format!("{digest}  {name}")) {
            return Err("backup mismatch");
        }
    }
    if read("backup/restore", 64)? != "e5 25\nf50 25\n" {
        return Err("unexpected original");
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Log {
    schema: u32,
    from: u64,
    serial: u64,
    events: VecDeque<Event>,
}
impl Log {
    fn valid(&self, t: u64) -> bool {
        self.schema == 41
            && self.from <= t
            && self.events.len() <= LIMIT
            && self
                .events
                .iter()
                .all(|x| x.valid() && x.at <= t && x.at >= self.from)
            && self
                .events
                .iter()
                .zip(self.events.iter().skip(1))
                .all(|(a, b)| a.at <= b.at)
    }
}
fn history(en: &Engine) -> Log {
    Log {
        schema: 41,
        from: en.from,
        serial: en.serial,
        events: en.events.clone(),
    }
}
fn fresh(ts: u64, at: u64) -> bool {
    if let (Some(dt), Some(da)) = (
        tick().ok().and_then(|t| t.checked_sub(ts)),
        wall().ok().and_then(|v| v.checked_sub(at)),
    ) {
        return dt <= 14 && da <= 14 && dt.abs_diff(da) <= 2;
    }
    false
}
fn live() -> R<Now> {
    let now: Now = read_json(NOW)?;
    if now.schema != 41 || !fresh(now.s.tick, now.s.at) || !enabled("observe") {
        return Err("stale");
    }
    Ok(now)
}
fn output<T: Serialize>(x: &T) -> R<()> {
    let s = serde_json::to_string(x).map_err(|_| "encode")?;
    writeln!(std::io::stdout().lock(), "{s}").map_err(|_| "out")
}
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Applied {
    at: u64,
    tick: u64,
    writes: [u32; 2],
    ok: bool,
    mode: [u16; 2],
}
#[derive(Serialize)]
struct Report {
    now: Now,
    events: VecDeque<Event>,
    controller: Option<Applied>,
}
fn report() -> R<()> {
    for _ in 0..3 {
        let now = live()?;
        let mut log: Log = read_json(EVENTS)?;
        if log.serial == now.serial && log.valid(wall()?) {
            log.events
                .retain(|e| e.at >= now.s.at.saturating_sub(RETENTION));
            let ctrl = read_json::<Applied>(CONTROL)
                .ok()
                .filter(|x| now.s.demand && enabled("demand") && fresh(x.tick, x.at));
            return output(&Report {
                now,
                events: log.events,
                controller: ctrl,
            });
        }
        std::thread::sleep(Duration::from_millis(30))
    }
    Err("event publication")
}
fn observe() -> R<()> {
    let _lock = lock("observe")?;
    input::toolchain()?;
    if !enabled("observe") {
        return Err("off");
    }
    let t = wall()?;
    let mut engine = if std::path::Path::new(DISK)
        .try_exists()
        .map_err(|_| "history check")?
    {
        let log: Log = read_json(DISK)?;
        if !log.valid(t) {
            return Err("invalid history");
        }
        let mut e = Engine::new(log.from, log.events);
        e.gap(t);
        e
    } else {
        Engine::new(t, VecDeque::new())
    };
    let mut written = None;
    let mut saved = None;
    let mut last_save = tick()?;
    let mut last_hash = last_save;
    loop {
        let work = Instant::now();
        if !enabled("observe") || stop() {
            break;
        }
        if tick()?.saturating_sub(last_hash) >= 120 {
            input::toolchain()?;
            last_hash = tick()?;
        }
        match capture() {
            Ok(x) => {
                let now = engine.step(x.data);
                if written != Some(engine.serial) {
                    write_json(EVENTS, &history(&engine), false)?;
                    written = Some(engine.serial)
                }
                write_json(NOW, &now, false)?;
                if saved != written
                    && (now.s.tick.saturating_sub(last_save) >= 600 || saved.is_none())
                {
                    write_json(DISK, &history(&engine), true)?;
                    saved = written;
                    last_save = now.s.tick
                }
            }
            Err(_) => {
                engine.gap(wall()?);
                let _ = fs::remove_file(NOW);
            }
        }
        wait(work, PERIOD)
    }
    // The current counter is retained even if the attribution wait hasn't completed.
    if engine.prev_pending() {
        engine.gap(wall()?)
    }
    if saved != Some(engine.serial) {
        write_json(DISK, &history(&engine), true)?
    }
    Ok(())
}
fn can_set(s: &Snapshot, i: usize, target: u16) -> bool {
    i < 2
        && matches!(
            (s.data.peers[i].ka, target),
            (ONLINE, IDLE) | (IDLE, ONLINE)
        )
}
fn apply(i: usize, target: u16, before: &Snapshot, restoring: bool) -> R<Snapshot> {
    if !can_set(before, i, target)
        || (!restoring && (!enabled("demand") || !enabled("observe") || stop()))
        || (restoring && (target != ONLINE || enabled("demand")))
    {
        return Err("operation not permitted");
    }
    if !restoring
        && (!before.data.site_ok
            || !before.data.guard_ok
            || hash_file(input::F50, 4096)? != input::NEW)
    {
        return Err("guard");
    }
    keepalive::set(before.data.ids[0], &before.mobile[i], target)?;
    let after = capture()?;
    if after.data.ids != before.data.ids
        || after.mobile != before.mobile
        || after.data.peers[i].ka != target
        || (0..5).any(|j| j != i && after.data.peers[j].ka != before.data.peers[j].ka)
    {
        return Err("postcondition");
    }
    Ok(after)
}
fn restore() -> R<()> {
    if enabled("demand") || !enabled("restoring") {
        return Err("restore interlock");
    }
    let _lock = lock("demand")?;
    input::toolchain()?;
    let mut state = capture()?;
    if !state.data.peers[..2]
        .iter()
        .all(|v| matches!(v.ka, ONLINE | IDLE))
    {
        return Err("unrecognized interval");
    }
    for i in 0..2 {
        if state.data.peers[i].ka == IDLE {
            state = apply(i, ONLINE, &state, true)?
        }
    }
    println!("PASS both original mobile keepalives retained or restored");
    Ok(())
}
fn evaluate(ctrl: &mut Applied) -> R<()> {
    let now = live()?;
    if now.s.peers[..2]
        .iter()
        .any(|p| !matches!(p.ka, ONLINE | IDLE))
    {
        return Err("unknown interval");
    }
    if !now.s.demand || !now.s.guard_ok || !now.s.site_ok {
        return Err("paused");
    }
    for i in 0..2 {
        let Some(target) = policy::intent(&now, i) else {
            continue;
        };
        input::toolchain()?;
        let before = capture()?;
        let a = now.s.peers[i];
        let b = before.data.peers[i];
        if now.s.ids != before.data.ids
            || b.ka != a.ka
            || !before.data.demand
            || !fresh(now.s.tick, now.s.at)
        {
            continue;
        }
        // Do not slow a peer that authenticated between the sample and this check.
        if target == IDLE
            && (a.hs != b.hs
                || a.rx != b.rx
                || b.hs > 0 && before.data.at.saturating_sub(b.hs) < policy::QUIET)
        {
            continue;
        }
        apply(i, target, &before, false)?;
        ctrl.writes[i] = ctrl.writes[i].saturating_add(1);
    }
    ctrl.mode = [now.s.peers[0].ka, now.s.peers[1].ka];
    Ok(())
}
fn demand() -> R<()> {
    let _lock = lock("demand")?;
    input::toolchain()?;
    let mut ctrl = Applied::default();
    while enabled("demand") && !stop() {
        let start = Instant::now();
        ctrl.ok = evaluate(&mut ctrl).is_ok();
        ctrl.at = wall()?;
        ctrl.tick = tick()?;
        write_json(CONTROL, &ctrl, false)?;
        wait(start, PERIOD)
    }
    Ok(())
}
fn main() {
    unsafe {
        libc::umask(0o077);
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
        let rl = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::setrlimit(libc::RLIMIT_CORE, &rl);
        libc::signal(libc::SIGTERM, stopped as *const () as usize);
        libc::signal(libc::SIGHUP, stopped as *const () as usize);
    }
    if let Err(e) = run() {
        eprintln!("u60-peers: {e}");
        std::process::exit(1)
    }
}
fn run() -> R<()> {
    let a = std::env::args().collect::<Vec<_>>();
    #[cfg(debug_assertions)]
    if a.get(1).map(String::as_str) == Some("--lab") {
        return lab::run(&a);
    }
    if a.len() != 2 {
        return Err("mode");
    }
    identity()?;
    match a[1].as_str() {
        "--observe" => observe(),
        "--demand" => demand(),
        "--report" => report(),
        "--restore" => restore(),
        "--check" => {
            input::toolchain()?;
            let s = capture()?.data;
            if !s.guard_ok || !s.site_ok || !s.peers[..2].iter().all(|p| matches!(p.ka, 25 | 600)) {
                return Err("guarded");
            }
            println!(
                "PASS 5 identified peers, mobile {} {}, three primaries protected",
                s.peers[0].ka, s.peers[1].ka
            );
            Ok(())
        }
        _ => Err("mode"),
    }
}
#[cfg(debug_assertions)]
mod lab;
