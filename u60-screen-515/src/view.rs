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
    let mut base = project(&f, at, tick, web)?;
    if let Some(report) = review::read_frame() {
        review::attach(&mut base, &report);
    }
    Some(base)
}
