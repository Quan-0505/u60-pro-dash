//! Routines shared by the two read-only production observers. There is no
//! network administration API. Reads are bounded, writes go to private files.
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
pub type R<T> = Result<T, &'static str>;
pub const TMP: &str = "/tmp/u60-m42";
pub const DATA: &str = "/data/u60-m42";
pub const OLD: &str = "/tmp/u60-online";
pub const PROXY: &str = "/tmp/u60-m42/proxy.json";
pub const M4: &str = "/tmp/u60-m4/now.json";
pub const M41: &str = "/tmp/u60-m41/now.json";
pub const MANIFEST: &str = "UNPROVISIONED_WATCH_MANIFEST";
static END: AtomicBool = AtomicBool::new(false);
extern "C" fn handler(_: libc::c_int) {
    END.store(true, Ordering::Relaxed);
}
pub fn stopping() -> bool {
    END.load(Ordering::Relaxed)
}
pub fn wall() -> u64 {
    unsafe { libc::time(std::ptr::null_mut()).max(0) as u64 }
}
pub fn mono() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) } == 0 {
        t.tv_sec.max(0) as u64
    } else {
        0
    }
}
pub fn within(now: u64, t: u64, limit: u64) -> bool {
    t > 0 && now >= t && now - t <= limit
}
pub fn wait(until: u64) {
    while mono() < until && !stopping() {
        std::thread::sleep(Duration::from_millis(200))
    }
}
pub fn bytes(path: &str, cap: usize) -> R<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "missing")?;
    let m = f.metadata().map_err(|_| "stat")?;
    if !m.is_file() || m.uid() != 0 || m.mode() & 0o022 != 0 || m.len() > cap as u64 {
        return Err("file");
    }
    let mut buf = Vec::new();
    f.take(cap as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|_| "read")?;
    if buf.len() > cap {
        return Err("limit");
    };
    Ok(buf)
}
pub fn text(path: &str, cap: usize) -> R<String> {
    String::from_utf8(bytes(path, cap)?).map_err(|_| "encoding")
}
pub fn object(path: &str, cap: usize) -> R<Value> {
    serde_json::from_slice(&bytes(path, cap)?).map_err(|_| "schema")
}
pub fn digest(buf: &[u8]) -> String {
    format!("{:x}", Sha256::digest(buf))
}
pub fn pin(path: &str, hash: &str, cap: usize) -> R<()> {
    if digest(&bytes(path, cap)?) != hash {
        Err("release")
    } else {
        Ok(())
    }
}
pub fn private(path: &str) -> R<()> {
    let m = fs::symlink_metadata(path).map_err(|_| "missing dir")?;
    if !m.is_dir() || m.uid() != 0 || m.mode() & 0o777 != 0o700 {
        return Err("private dir");
    }
    Ok(())
}
pub fn identity() -> R<()> {
    unsafe {
        libc::umask(0o077);
        let n = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if libc::setrlimit(libc::RLIMIT_CORE, &n) != 0
            || libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
            || libc::geteuid() != 0
        {
            return Err("identity");
        }
        libc::signal(libc::SIGTERM, handler as *const () as usize);
        libc::signal(libc::SIGINT, handler as *const () as usize);
        libc::signal(libc::SIGHUP, handler as *const () as usize);
    }
    if std::env::consts::ARCH != "aarch64"
        || text("/proc/sys/kernel/hostname", 80)?.trim() != "ZTE-U60Pro"
        || !text("/proc/device-tree/model", 256)?.contains("SDXPINN IDP MBB")
        || mono() == 0
        || wall() < 1700000000
    {
        return Err("identity");
    }
    for p in [DATA, "/data/u60-m42/backup", "/data/u60-m42/stage", TMP] {
        private(p)?
    }
    pin("/data/u60-m42/backup/SHA256SUMS", MANIFEST, 4096)
}
pub fn lock(name: &str) -> R<File> {
    let f = OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(format!("{TMP}/{name}.lock"))
        .map_err(|_| "open lock")?;
    let m = f.metadata().map_err(|_| "stat lock")?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != 0
        || m.mode() & 0o077 != 0
        || unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0
    {
        return Err("locked");
    }
    Ok(f)
}
pub fn enabled(name: &str) -> bool {
    text(&format!("{DATA}/{name}"), 32).is_ok_and(|s| s == "enabled\n")
        && fs::symlink_metadata("/data/u60-ops/observe.active")
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}
pub fn put(path: &str, buf: &[u8], persist: bool) -> R<()> {
    let (dir, _) = path.rsplit_once('/').ok_or("dir")?;
    if !matches!(dir, TMP | OLD | "/data/u60-m42/archive") {
        return Err("destination");
    }
    private(dir)?;
    let tmp = format!("{path}.next");
    if let Ok(m) = fs::symlink_metadata(&tmp) {
        if !m.is_file() || m.nlink() != 1 || m.uid() != 0 || m.mode() & 0o077 != 0 {
            return Err("stale temp");
        }
        fs::remove_file(&tmp).map_err(|_| "temp")?
    }
    let mut h = OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create_new(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)
        .map_err(|_| "create")?;
    h.write_all(buf).map_err(|_| "write")?;
    if persist {
        h.sync_all().map_err(|_| "sync")?
    }
    drop(h);
    fs::rename(tmp, path).map_err(|_| "publish")?;
    if persist {
        File::open(dir)
            .and_then(|f| f.sync_all())
            .map_err(|_| "sync dir")?
    }
    Ok(())
}
pub fn save<T: Serialize>(path: &str, v: &T, persist: bool) -> R<()> {
    put(path, &serde_json::to_vec(v).map_err(|_| "json")?, persist)
}
pub fn number(x: &Value) -> u64 {
    x.as_u64().unwrap_or_default()
}
pub fn field<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let mut parts = s
        .split_ascii_whitespace()
        .filter_map(|x| x.split_once('='))
        .filter(|(x, _)| *x == k);
    let v = parts.next()?.1;
    parts.next().is_none().then_some(v)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clocks() {
        assert!(within(130, 100, 30));
        assert!(!within(80, 100, 30));
        assert!(!within(1, 0, 30));
    }
    #[test]
    fn duplicates() {
        assert_eq!(field("a=A b=B a=X", "a"), None);
        assert_eq!(field("a=x b=y", "a"), Some("x"));
    }
    #[test]
    fn no_wrong_output() {
        assert!(put("/tmp/incorrect", b"x", false).is_err());
    }
}
