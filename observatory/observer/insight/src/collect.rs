//! Read-only sensors. No network sockets are created here. ubus uses local IPC.
//! Only numeric modem measurements and a single configuration hash are consumed.
use crate::{
    assess,
    model::*,
    store::{now, read, read_json, tick, RUN},
};
use serde_json::Value as V;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    os::unix::{fs::MetadataExt, io::AsRawFd},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const TRAFFIC: &str = "/data/plugins/u60_traffic";
const PRESERVE: &str = "/data/u60-m4/ref/preserve";
const DIGEST: &str = "UNPROVISIONED_FILE_BASELINE";
const M2: &str = "/tmp/u60-m2/snapshot.json";
const MESH: &str = "/tmp/u60-m2/mesh.json";

fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn radio(v: &V, at: u64) -> Option<Radio> {
    Radio::read(v, at)
}
// Subprocess output is limited in both bytes and time. Do not inherit any
// credentials, terminal or management file descriptors from a shell.
fn local(program: &str, args: &[&str], max: usize) -> Option<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/nonexistent")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now()
        + Duration::from_millis(if program == "/usr/sbin/chroot" {
            400
        } else {
            1650
        });
    let res = (|| {
        let mut pipe = child.stdout.take()?;
        let fd = pipe.as_raw_fd();
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            return None;
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        while Instant::now() < until {
            match pipe.read(&mut buf) {
                Ok(0) => {
                    if let Some(done) = child.try_wait().ok()? {
                        return done.success().then_some(data);
                    }
                }
                Ok(n) if data.len() + n <= max => {
                    data.extend_from_slice(&buf[..n]);
                    continue;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                _ => return None,
            }
            thread::sleep(Duration::from_millis(8));
        }
        None
    })();
    if res.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    res
}
fn read_radio(at: u64) -> Option<Radio> {
    let v = local(
        "/bin/ubus",
        &[
            "-t",
            "1",
            "call",
            "zte_nwinfo_api",
            "nwinfo_get_netinfo",
            "{}",
        ],
        65536,
    )?;
    radio(&serde_json::from_slice(&v).ok()?, at)
}
fn installer() -> FileState {
    let Some(v)=local("/usr/bin/sqlite3",&["-batch","-bail","-init","/dev/null",
        "file:/data/ufi-tools/data/ufi-tools.db?mode=ro",
        "PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;SELECT hex(sha3(value,256)) FROM kv WHERE key='custom_head' AND typeof(value)='text';"],150) else{return FileState::Unknown};
    match std::str::from_utf8(&v).unwrap_or("").trim() {
        "9225E30955E2731E4A4C812554C1E802459B7561080E1D96A0052B92D75DC22E" => FileState::Managed,
        "C0671DD8762389305F30D72D5E40D365B9F1658564B694DE93AE3E3240866F21" => FileState::Legacy,
        "" => FileState::Missing,
        _ => FileState::Foreign,
    }
}
pub fn sampler_hash(v: &[u8]) -> FileState {
    match hash(v).as_str() {
        "UNPROVISIONED_SAMPLER" => FileState::Managed,
        "UNPROVISIONED_LEGACY_SAMPLER" => FileState::Legacy,
        _ => FileState::Foreign,
    }
}
fn sampler() -> FileState {
    let f = format!("{TRAFFIC}/u60_traffic_daemon.sh");
    let Ok(a) = fs::symlink_metadata(&f) else {
        return FileState::Missing;
    };
    if !a.is_file() || a.uid() != 0 || a.gid() != 0 || a.mode() & 0o7777 != 0o755 || a.nlink() != 1
    {
        return FileState::Unsafe;
    }
    read(&f, 16384).map_or(FileState::Foreign, |x| sampler_hash(&x))
}
fn single() -> Option<bool> {
    let raw = read(&format!("{TRAFFIC}/u60_traffic_daemon.pid"), 32)?;
    let p = std::str::from_utf8(&raw)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|v| *v > 1 && *v <= 4194304)?;
    let pin = fs::symlink_metadata("/tmp/u60-traffic-sampler.lock").ok()?;
    if !pin.is_file() || pin.uid() != 0 {
        return Some(false);
    }
    let expected = format!("{TRAFFIC}/u60_traffic_daemon.sh");
    if !read(&format!("/proc/{p}/cmdline"), 4096)?
        .split(|b| *b == 0)
        .any(|word| word == expected.as_bytes())
    {
        return Some(false);
    }
    // ash may move fd 9 to 11. Match device + inode and the kernel's
    // exclusive lock, including a lock inherited from the flock utility.
    for entry in fs::read_dir(format!("/proc/{p}/fd"))
        .ok()?
        .take(128)
        .flatten()
    {
        let Ok(m) = fs::metadata(entry.path()) else {
            continue;
        };
        if m.ino() != pin.ino() || m.dev() != pin.dev() {
            continue;
        }
        let info = fs::read_to_string(
            std::path::PathBuf::from(format!("/proc/{p}/fdinfo")).join(entry.file_name()),
        )
        .ok()?;
        if held(&info) {
            return Some(true);
        }
    }
    Some(false)
}
fn held(info: &str) -> bool {
    info.lines().any(|line| {
        line.strip_prefix("lock:").is_some_and(|v| {
            v.split_whitespace()
                .skip(1)
                .take(3)
                .eq(["FLOCK", "ADVISORY", "WRITE"])
        })
    })
}
fn inventory() -> Option<(u8, u32)> {
    let reference = read(PRESERVE, 4096)?;
    if hash(&reference) != DIGEST {
        return None;
    }
    let mut checked = 0;
    let mut drift = 0;
    for (i, line) in std::str::from_utf8(&reference).ok()?.lines().enumerate() {
        let (sum, file) = line.split_once("  ")?;
        // Large binaries are checked by the operator's explicit full verification.
        if matches!(
            file,
            "/data/u60-m2/bin/u60-web"
                | "/data/u60-m2/bin/u60d"
                | "/data/u60-m2/bin/u60-screen"
                | "/data/u60-m3/bin/u60-mesh"
        ) {
            continue;
        }
        checked += 1;
        if !read(file, 131072).is_some_and(|v| hash(&v) == sum) {
            drift |= 1u32.checked_shl(i as u32)?
        }
    }
    Some((checked, drift))
}

// Map only the known site subnet on the interface selected by the M3 policy.
// A public key is joined transiently in memory and never retained, even hashed.
fn handshake(allowed: &str, times: &str, site: u8) -> Option<u64> {
    let cidr = format!("198.18.{site}.0/24");
    let mut owners = allowed.lines().filter_map(|row| {
        let mut words = row.split_whitespace();
        let owner = words.next()?;
        words
            .any(|c| c.trim_end_matches(',') == cidr)
            .then_some(owner)
    });
    let owner = owners.next()?;
    if owners.next().is_some() {
        return None;
    }
    let mut stamps = times.lines().filter_map(|row| {
        let mut words = row.split_whitespace();
        if words.next()? != owner {
            return None;
        }
        words.next()?.parse::<u64>().ok()
    });
    let at = stamps.next()?;
    (stamps.next().is_none() && at > 0).then_some(at)
}
fn peers() -> [Option<u64>; 3] {
    let mut result = [None; 3];
    if !read("/data/owrt-root/usr/bin/wg", 2097152).is_some_and(|v| {
        hash(&v) == "UNPROVISIONED_WG_TOOL"
    }) {
        return result;
    }
    for (dev, ids) in [("wg_u60", &[3u8, 4][..]), ("wg-u60", &[5u8][..])] {
        let show = |field| {
            String::from_utf8(local(
                "/usr/sbin/chroot",
                &["/data/owrt-root", "/usr/bin/wg", "show", dev, field],
                32768,
            )?)
            .ok()
        };
        let Some(allowed) = show("allowed-ips") else {
            continue;
        };
        let Some(times) = show("latest-handshakes") else {
            continue;
        };
        for n in ids {
            result[(n - 3) as usize] = handshake(&allowed, &times, *n)
        }
    }
    result
}
#[derive(Default)]
pub struct Collector {
    stamps: [Option<u64>; 3],
    peer_tick: Option<u64>,
    previous_bad: bool,
    prev: Option<Count>,
    radio: Option<Radio>,
    radio_tick: Option<u64>,
    owner: Owner,
    owner_tick: Option<u64>,
}
fn due(last: Option<u64>, now: u64, step: u64) -> bool {
    last.is_none_or(|n| now < n || now - n >= step)
}
impl Collector {
    pub fn take(&mut self) -> Sample {
        let t = tick();
        if due(self.radio_tick, t, 30) {
            self.radio = read_radio(now());
            self.radio_tick = Some(t)
        }
        if due(self.owner_tick, t, 120) {
            self.owner.installer = installer();
            self.owner.installer_at = now();
            (self.owner.checked, self.owner.drift) = inventory().unwrap_or_default();
            self.owner.checked_at = now();
            self.owner_tick = Some(t);
        }
        let snap = read_json(M2, 32768).unwrap_or_default();
        let mesh = read_json(MESH, 16384).unwrap_or_default();
        let current = Count::get();
        let at = now();
        let t = current.tick;
        let mut core = assess::core(at, t, &snap, &mesh);
        let bad = core.sites.iter().any(|s| s.wg == Mark::Bad);
        if due(self.peer_tick, t, 60) || (bad && !self.previous_bad) {
            self.stamps = peers();
            self.peer_tick = Some(t);
        }
        self.previous_bad = bad;
        for (s, ts) in core.sites.iter_mut().zip(self.stamps) {
            s.handshake_s = ts.and_then(|q| at.checked_sub(q));
        }
        self.owner.sampler = sampler();
        self.owner.single = Mark::from(single() == Some(true));
        self.owner.raw_s = fs::symlink_metadata(format!("{TRAFFIC}/raw.db"))
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| at.checked_sub(m.mtime().try_into().ok()?));
        let flow = compare(self.prev.as_ref(), &current);
        self.prev = Some(current);
        let business = read_json::<Tests>(&format!("{RUN}/business.json"), 4096)
            .filter(|v| assess::valid_test(v, at, t));
        Sample {
            at,
            tick: t,
            core,
            flow,
            owner: self.owner,
            radio: self
                .radio
                .filter(|r| at.checked_sub(r.at).is_some_and(|d| d <= 60)),
            business,
        }
    }
}

fn small(path: &str) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}
fn sum(nums: &[u64]) -> Option<u64> {
    nums.iter().try_fold(0u64, |v, n| v.checked_add(*n))
}
fn net(dev: &str, label: &str) -> Option<Delta> {
    let s = dev.lines().find_map(|s| {
        let (k, v) = s.split_once(':')?;
        (k.trim() == label).then_some(v)
    })?;
    let a = s
        .split_whitespace()
        .take(16)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if a.len() != 16 {
        return None;
    }
    Some(Delta {
        down: a[0],
        up: a[8],
        errors: a[2].checked_add(a[10])?,
        drops: a[3].checked_add(a[11])?,
    })
}
fn tcp(snmp: &str) -> Option<(u64, u64)> {
    let mut lines = snmp.lines().filter_map(|s| s.strip_prefix("Tcp:"));
    let head = lines.next()?;
    let body = lines.next()?;
    let get = |k: &str| {
        body.split_whitespace()
            .nth(head.split_whitespace().position(|a| a == k)?)?
            .parse()
            .ok()
    };
    Some((get("OutSegs")?, get("RetransSegs")?))
}
fn cpu(stat: &str) -> Option<(u64, u64)> {
    let a = stat
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if a.len() != 8 {
        return None;
    }
    Some((sum(&a)?, sum(&a[3..5])?))
}
fn listeners() -> Mark {
    let Ok(handle) = fs::File::open("/proc/net/tcp") else {
        return Mark::Unknown;
    };
    let mut proxy = false;
    let mut control = false;
    for (i, line) in BufReader::new(handle).lines().enumerate() {
        if i > 4096 {
            return Mark::Unknown;
        }
        let Ok(line) = line else { return Mark::Unknown };
        let mut it = line.split_whitespace();
        let addr = it.nth(1).unwrap_or("");
        // Linux lists TCP_LISTEN entries before connected sockets.
        if it.nth(1) != Some("0A") {
            if i > 0 {
                break;
            }
            continue;
        }
        if !addr.starts_with("00000000:") && !addr.starts_with("0100A8C0:") {
            continue;
        }
        if addr.ends_with(":1F91") {
            proxy = true
        }
        if addr.ends_with(":2382") {
            control = true
        }
        if proxy && control {
            return Mark::Ok;
        }
    }
    Mark::Bad
}
#[derive(Default)]
struct Count {
    tick: u64,
    link: Option<u64>,
    flips: Option<u64>,
    listen: Mark,
    dev: [Option<Delta>; 6],
    cpu: Option<(u64, u64)>,
    tcp: Option<(u64, u64)>,
}
impl Count {
    fn get() -> Self {
        let dev = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        Self {
            tick: tick(),
            link: small("/sys/class/net/rmnet_data0/carrier"),
            flips: small("/sys/class/net/rmnet_data0/carrier_changes"),
            listen: listeners(),
            dev: [
                "rmnet_data0",
                "br-lan",
                "utun",
                "wg_u60",
                "wg-u60",
                "tailscale0",
            ]
            .map(|k| net(&dev, k)),
            cpu: fs::read_to_string("/proc/stat").ok().and_then(|v| cpu(&v)),
            tcp: fs::read_to_string("/proc/net/snmp")
                .ok()
                .and_then(|v| tcp(&v)),
        }
    }
}
fn diff(from: Option<Delta>, to: Option<Delta>) -> Option<Delta> {
    let (a, b) = (from?, to?);
    Some(Delta {
        down: b.down.checked_sub(a.down)?,
        up: b.up.checked_sub(a.up)?,
        errors: b.errors.checked_sub(a.errors)?,
        drops: b.drops.checked_sub(a.drops)?,
    })
}
fn compare(prev: Option<&Count>, b: &Count) -> Flow {
    let mut f = Flow {
        link: b
            .link
            .filter(|n| *n <= 1)
            .map_or(Mark::Unknown, |x| Mark::from(x == 1)),
        listeners: b.listen,
        ..Flow::default()
    };
    let Some(a) = prev else { return f };
    f.elapsed = b
        .tick
        .checked_sub(a.tick)
        .filter(|dt| (1..=core_protocol::policy::FLOW_SECONDS).contains(dt));
    if f.elapsed.is_none() {
        f.reset = true;
        return f;
    }
    let ds: [Option<Delta>; 6] = std::array::from_fn(|i| diff(a.dev[i], b.dev[i]));
    f.reset = (0..6).any(|i| ds[i].is_none() && (a.dev[i].is_some() || b.dev[i].is_some()));
    [f.wan, f.lan, f.tun, f.wg3_4, f.wg5, f.ts] = ds;
    if let (Some(x), Some(y)) = (a.flips, b.flips) {
        f.flips = y.checked_sub(x);
        f.reset |= f.flips.is_none()
    }
    if let (Some((s, r)), Some((t, z))) = (a.tcp, b.tcp) {
        f.sent = t.checked_sub(s);
        f.retrans = z.checked_sub(r);
        f.reset |= f.sent.is_none() || f.retrans.is_none();
    }
    if let (Some((n, i)), Some((m, j))) = (a.cpu, b.cpu) {
        f.cpu = m
            .checked_sub(n)
            .and_then(|dt| {
                dt.checked_sub(j.checked_sub(i)?)?
                    .checked_mul(100)?
                    .checked_div(dt)
            })
            .and_then(|n| n.try_into().ok())
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_exclusive_lock() {
        assert!(held(
            "flags: 01\nlock:\t1: FLOCK  ADVISORY  WRITE 82 00:10:54 0 EOF"
        ));
        assert!(!held("flags: 01\nlock: 1: FLOCK ADVISORY READ 82 00:10:54"));
        assert!(!held("flags: 01"));
    }
    #[test]
    fn join_only_matching_peer() {
        assert_eq!(
            handshake(
                "alpha 198.18.3.0/24, other\nbeta 198.18.4.0/24",
                "beta 0\nalpha 37",
                3
            ),
            Some(37)
        );
        assert_eq!(
            handshake(
                "alpha 198.18.3.0/24\nbeta 198.18.3.0/24",
                "beta 30\nalpha 37",
                3
            ),
            None
        );
        assert_eq!(handshake("alpha 198.18.3.0/24", "alpha 0", 3), None);
    }
    #[test]
    fn kernel_counts() {
        assert_eq!(tcp("Tcp: OutSegs RetransSegs\nTcp: 120 9"), Some((120, 9)));
        assert_eq!(cpu("cpu  1 2 3 4 5 6 7 8 9"), Some((36, 9)));
        assert_eq!(
            net(" dummy: 123 1 0 3 0 0 0 0 239 1 0 4 0 0 0 0", "dummy")
                .unwrap()
                .drops,
            7
        );
        assert_eq!(net(" dummy: 1 1", "dummy"), None);
    }
    #[test]
    fn intervals_enter_history_as_bytes_per_second() {
        let start = Count { tick: 10, dev: [Some(Delta::default()); 6], ..Count::default() };
        let end = Count {
            tick: 14,
            dev: [Some(Delta { down: 1200, up: 240, ..Delta::default() }); 6],
            ..Count::default()
        };
        let flow = compare(Some(&start), &end);
        assert_eq!(flow.wan.unwrap().down, 1200);
        let mut segment = crate::history::Segment::new(600);
        assert!(segment.push(&Sample { at: 600, flow, ..Sample::default() }, &[]));
        let minute = &segment.minutes[0];
        assert_eq!((minute.down, minute.up), (Some(300), Some(60)));
    }
    #[test]
    fn broken_interval_is_not_zero_throughput() {
        let start = Count { tick: 10, ..Count::default() };
        for tick in [9, 10, 31] {
            let end = Count { tick, ..Count::default() };
            let flow = compare(Some(&start), &end);
            assert!(flow.reset && flow.elapsed.is_none());
            let mut segment = crate::history::Segment::new(600);
            assert!(segment.push(&Sample { at: 600, flow, ..Sample::default() }, &[]));
            assert_eq!(segment.minutes[0].down, None);
        }
    }
    #[test]
    fn radio_history_uses_the_weakest_reading_without_identifiers() {
        let mut segment = crate::history::Segment::new(600);
        for (at, dbm) in [(600, -91), (610, -110), (620, -80)] {
            let data = serde_json::json!({"nr5g_rsrp":dbm,"network_provider":"private-marker"});
            let s = Sample { at, radio: radio(&data, at), ..Sample::default() };
            assert!(segment.push(&s, &[]));
        }
        assert_eq!(segment.minutes[0].dbm, Some(-110));
        assert!(!serde_json::to_string(&segment).unwrap().contains("private-marker"));
    }
    #[test]
    fn declining_counters_are_unknown() {
        let a = Count {
            tick: 50,
            dev: [Some(Delta {
                down: 90,
                ..Delta::default()
            }); 6],
            ..Count::default()
        };
        let b = Count {
            tick: 60,
            dev: [Some(Delta::default()); 6],
            ..Count::default()
        };
        assert!(compare(Some(&a), &b).reset);
        assert!(compare(Some(&a), &b).wan.is_none());
        assert!(compare(Some(&b), &a).elapsed.is_none());
        assert!(!compare(None, &a).reset);
    }
}
