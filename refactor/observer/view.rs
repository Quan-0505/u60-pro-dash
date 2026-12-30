//! Linux access checks and clock sampling for the read-only projections.
pub use core_protocol::projection::*;
use serde_json::Value;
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
pub fn live(web: bool) -> Option<Value> {
    if !directory(RUN, 61060, 0o710) {
        return None;
    }
    let f: Facts = serde_json::from_slice(&read(FRAME, 61060, 0o640, 8192)?).ok()?;
    let (at, tick) = clock()?;
    let mut base = project(&f, at, tick, web)?;
    if let Some(report) = review::read_frame() {
        review::attach(&mut base, &report);
    }
    Some(base)
}
