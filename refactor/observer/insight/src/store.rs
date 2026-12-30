use crate::{assess, collect::Collector, history::*, model::*};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const RUN: &str = "/tmp/u60-m4";
const ROOT: &str = "/data/u60-m4";
const ARC: &str = "/data/u60-m4/archive";
const SERVICE: &str = "/data/u60-m4/u60-insight";
const START: u64 = 1797206400; // Ignore pre-sync cold boot clocks.
const STEP: u64 = 10;
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed)
}
fn ensure(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}
fn private(dir: &str) -> io::Result<()> {
    let m = fs::symlink_metadata(dir)?;
    ensure(
        m.is_dir()
            && m.uid() == 0
            && m.gid() == 0
            && m.mode() & 0o7777 == 0o700
            && fs::canonicalize(dir)? == std::path::Path::new(dir),
    )
}
fn prepare(dir: &str) -> io::Result<()> {
    if !std::path::Path::new(dir).try_exists()? {
        fs::DirBuilder::new().mode(0o700).create(dir)?
    }
    private(dir)
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn tick() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) } == 0 {
        t.tv_sec as u64
    } else {
        0
    }
}
pub fn read(p: &str, max: usize) -> Option<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(p)
        .ok()?;
    let a = f.metadata().ok()?;
    if !a.is_file() || a.uid() != 0 || a.len() > max as u64 {
        return None;
    }
    let mut data = Vec::with_capacity(a.len() as usize);
    f.take(max as u64 + 1).read_to_end(&mut data).ok()?;
    (data.len() <= max).then_some(data)
}
pub fn read_json<T: DeserializeOwned>(p: &str, max: usize) -> Option<T> {
    serde_json::from_slice(&read(p, max)?).ok()
}
fn emit<T: Serialize>(v: &T) -> io::Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, v)?;
    out.write_all(b"\n")
}
fn atomic<T: Serialize>(dir: &str, key: &str, v: &T, sync: bool) -> io::Result<()> {
    private(dir)?;
    let data = serde_json::to_vec(v)?;
    ensure(data.len() <= MAX_BYTES)?;
    let dest = format!("{dir}/{key}");
    let tmp = format!("{dest}.new");
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .mode(0o600)
        .open(&tmp)?;
    let m = f.metadata()?;
    ensure(m.is_file() && m.uid() == 0 && m.nlink() == 1 && m.mode() & 0o7777 == 0o600)?;
    f.set_len(0)?;
    f.write_all(&data)?;
    if sync {
        f.sync_all()?
    }
    fs::rename(&tmp, &dest)?;
    if sync {
        File::open(dir)?.sync_all()?
    }
    Ok(())
}
fn name(slot: u64) -> String {
    format!("part-{:03}.json", slot % SLOTS)
}
fn checkpoint(s: &Segment) -> io::Result<()> {
    if s.minutes.is_empty() {
        return Ok(());
    }
    ensure(s.valid())?;
    let file = name(s.slot);
    let path = format!("{ARC}/{file}");
    if std::path::Path::new(&path).try_exists()? {
        let prev = read_json::<Segment>(&path, MAX_BYTES).ok_or(io::ErrorKind::InvalidData)?;
        ensure(prev.valid() && name(prev.slot) == file && prev.last() <= s.last())?;
        if prev == *s {
            return Ok(());
        }
        // An already durable minute cannot be silently replaced by a
        // different series for this same segment after an interruption.
        if prev.slot == s.slot {
            ensure(
                prev.minutes.len() <= s.minutes.len()
                    && prev.minutes.iter().zip(&s.minutes).all(|(a, b)| {
                        a.t == b.t && a.end <= b.end && a.n <= b.n && b.edges.starts_with(&a.edges)
                    }),
            )?;
        }
    }
    atomic(ARC, &file, s, true)
}
fn load_segments(at: u64, all: bool) -> (BTreeMap<u64, Segment>, usize) {
    let mut map = BTreeMap::new();
    let mut bad = 0;
    let mut files = vec![(format!("{RUN}/recent.json"), None)];
    let slot = at / PERIOD;
    let start = if all {
        slot.saturating_sub(SLOTS - 1)
    } else {
        slot
    };
    files.extend((start..=slot).map(|i| (format!("{ARC}/{}", name(i)), Some(i % SLOTS))));
    for (path, id) in files {
        if matches!(std::path::Path::new(&path).try_exists(), Ok(false)) {
            continue;
        }
        match read_json::<Segment>(&path, MAX_BYTES) {
            Some(v) if id.is_none_or(|n| v.slot % SLOTS == n) => {
                if !merge(&mut map, v, at) {
                    bad += 1
                }
            }
            _ => bad += 1,
        }
    }
    (map, bad)
}
#[derive(Serialize)]
struct Replay {
    schema: u8,
    at: u64,
    retention_s: u64,
    invalid: usize,
    minutes: Vec<Minute>,
}
fn history() -> io::Result<()> {
    private(ARC)?;
    private(RUN)?;
    let at = now();
    ensure(at >= START)?;
    let (map, invalid) = load_segments(at, true);
    let mut minutes = vec![];
    for s in map.into_values() {
        for m in s.minutes {
            if m.t >= at.saturating_sub(KEEP) && m.end <= at {
                minutes.push(m)
            }
        }
    }
    emit(&Replay {
        schema: core_protocol::policy::OBSERVER_SCHEMA,
        at,
        retention_s: KEEP,
        invalid,
        minutes,
    })
}
fn record() -> io::Result<()> {
    private(RUN)?;
    let mut data = vec![];
    io::stdin().take(4097).read_to_end(&mut data)?;
    ensure(data.len() <= 4096)?;
    let mut v: Tests = serde_json::from_slice(&data)?;
    ensure(v.tick == 0 && v.at == 0)?;
    v.at = now();
    v.tick = tick();
    ensure(v.at >= START && assess::valid_test(&v, v.at, v.tick))?;
    atomic(RUN, "business.json", &v, false)?;
    emit(&v)
}
fn inspect() -> io::Result<()> {
    let s = Collector::default().take();
    let issues = assess::diagnose(&s);
    emit(&serde_json::json!({"schema":4,"sample":s,"issues":issues}))
}
fn status() -> io::Result<()> {
    private(RUN)?;
    let v: serde_json::Value =
        read_json(&format!("{RUN}/now.json"), 32768).ok_or(io::ErrorKind::InvalidData)?;
    let s = &v["sample"];
    let dt = now().checked_sub(s["at"].as_u64().ok_or(io::ErrorKind::InvalidData)?);
    let ds = tick().checked_sub(s["tick"].as_u64().ok_or(io::ErrorKind::InvalidData)?);
    ensure(
        v["schema"] == 4 && matches!((dt,ds),(Some(a),Some(b)) if a<=25&&b<=25&&a.abs_diff(b)<=3),
    )?;
    emit(&v)
}
fn observer_lock() -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .mode(0o600)
        .open(format!("{RUN}/observer.lock"))?;
    let m = file.metadata()?;
    ensure(m.uid() == 0 && m.nlink() == 1 && m.is_file() && m.mode() & 0o7777 == 0o600)?;
    ensure(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0)?;
    Ok(file)
}
fn observe() -> io::Result<()> {
    ensure(fs::read_link("/proc/self/exe")? == std::path::Path::new(SERVICE))?;
    private(ROOT)?;
    prepare(RUN)?;
    prepare(ARC)?;
    let _held = observer_lock()?;
    unsafe {
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
        libc::setpriority(libc::PRIO_PROCESS, 0, 12);
    }
    let mut sensor = Collector::default();
    let start = now();
    let mut observed = 0;
    let mut part = None::<Segment>;
    let mut archive_ok = true;
    let mut previous = None::<(u64, u64)>;
    let mut last_flush_error = None;
    let mut last_saved = 0u64;
    while !STOP.load(Ordering::Relaxed) {
        let deadline = Instant::now() + Duration::from_secs(STEP);
        let s = sensor.take();
        observed += 1;
        let mut issues = assess::diagnose(&s);
        let at = s.at;
        let jump=previous.is_some_and(|(p,u)|{
            !matches!((at.checked_sub(p),s.tick.checked_sub(u)),(Some(a),Some(b)) if a>0&&a<=20&&b>0&&a.abs_diff(b)<=3)
        });
        previous = Some((at, s.tick));
        if jump || at < START {
            issues.push(Issue {
                k: Kind::ClockGap,
                l: 2,
                s: 0,
            })
        }
        if at >= START {
            if part.is_none() {
                let (mut map, bad) = load_segments(at, false);
                archive_ok = bad == 0;
                part = map.remove(&(at / PERIOD));
                if let Some((_, old)) = map.pop_last() {
                    if checkpoint(&old).is_err() {
                        archive_ok = false
                    }
                }
            }
            if let Some(v) = part.as_ref().filter(|v| v.slot < at / PERIOD) {
                // Do not write more often on an unstable wall clock. Retain the
                // last diagnostics in RAM and mark failed persistence explicitly.
                let allowed = last_saved == 0 || s.tick.saturating_sub(last_saved) >= 60;
                archive_ok = allowed && checkpoint(v).is_ok();
                if archive_ok {
                    last_saved = s.tick;
                    last_flush_error = None
                } else {
                    last_flush_error = Some(s.tick)
                }
                part = None;
            }
            if !archive_ok || last_flush_error.is_some() {
                issues.push(Issue {
                    k: Kind::StorageGap,
                    l: 2,
                    s: 0,
                })
            }
            let seg = part.get_or_insert_with(|| Segment::new(at));
            if !seg.push(&s, &issues) || atomic(RUN, "recent.json", seg, false).is_err() {
                archive_ok = false
            }
        } else {
            archive_ok = false
        }
        let cur = Current {
            schema: core_protocol::policy::OBSERVER_SCHEMA,
            sample: s,
            issues,
            archive_ok,
            started: start,
            observed,
        };
        atomic(RUN, "now.json", &cur, false)?;
        while Instant::now() < deadline && !STOP.load(Ordering::Relaxed) {
            std::thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(500)),
            )
        }
    }
    if let Some(seg) = part {
        checkpoint(&seg)?
    }
    Ok(())
}
pub fn run() -> io::Result<()> {
    unsafe {
        libc::umask(0o077);
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
        let limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::setrlimit(libc::RLIMIT_CORE, &limit);
    }
    let a: Vec<_> = std::env::args_os().collect();
    ensure(a.len() == 2)?;
    match a[1].to_str() {
        Some("--run") => observe(),
        Some("--check") => inspect(),
        Some("--record") => record(),
        Some("--history") => history(),
        Some("--now") => status(),
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}
