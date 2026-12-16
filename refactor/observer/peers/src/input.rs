//! Read only the four public selectors. Keys are short lived join keys;
//! never take a dump, export a key, inspect a PSK or copy an endpoint.
use crate::{hash_file, read, sha, tick, wall, R, ROOT};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap as Map,
    os::unix::fs::MetadataExt,
    process::{Command, Stdio},
};
const WGBIN: &str = "/data/owrt-root/usr/bin/wg";
pub const F50: &str = "/data/scripts/wg-u60-f50";
pub const SYNC: &str = "/data/scripts/wg-u60-endpoint-sync";
pub const OLD: &str = "UNPROVISIONED_LEGACY_PEER_SCRIPT";
pub const NEW: &str = "UNPROVISIONED_PEER_SCRIPT";
const SYNC_HASH: &str = "UNPROVISIONED_ENDPOINT_SYNC";
pub const SHARED: &str = "wg-u60";
pub const SECOND: &str = "wg_u60";
pub const BACKUP: &str = "UNPROVISIONED_BACKUP_INDEX";
#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    pub rx: u64,
    pub tx: u64,
    pub hs: u64,
    pub ka: u16,
}
#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    pub tx_drop: u64,
    pub rx_drop: u64,
    pub errors: u64,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub at: u64,
    pub tick: u64,
    pub ids: [u32; 2],
    pub stats: [Stats; 2],
    pub peers: [Peer; 5],
    pub site_ok: bool,
    pub guard_ok: bool,
    pub demand: bool,
}
pub struct Snapshot {
    pub data: Sample,
    pub mobile: [String; 2],
}
pub fn toolchain() -> R<()> {
    if hash_file(WGBIN, 2097152)?
        != "UNPROVISIONED_WG_TOOL"
        || std::fs::canonicalize("/usr/sbin/chroot").map_err(|_| "chroot")?
            != std::path::Path::new("/bin/busybox")
        || hash_file("/bin/busybox", 4194304)?
            != "UNPROVISIONED_BUSYBOX"
    {
        return Err("wg tools");
    };
    Ok(())
}
fn show(field: &str) -> R<String> {
    if !matches!(
        field,
        "allowed-ips" | "persistent-keepalive" | "latest-handshakes" | "transfer"
    ) {
        return Err("selector");
    }
    let a = Command::new("/usr/sbin/chroot")
        .args(["/data/owrt-root", "/usr/bin/wg", "show", "all", field])
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "wg")?;
    if !a.status.success() || a.stdout.len() > 32768 {
        return Err("wg command");
    }
    String::from_utf8(a.stdout).map_err(|_| "wg encoding")
}
fn has(src: &str, token: &str) -> bool {
    src.split(|c: char| !(c.is_ascii_alphanumeric() || "+/=".contains(c)))
        .any(|v| v == token)
        || src.contains(&format!("={token}\n"))
}
fn mapping(allowed: &str, expected: &str, e5: &str, f50: &str) -> R<[String; 5]> {
    let mut lines = allowed.lines().collect::<Vec<_>>();
    lines.sort_unstable();
    if lines.len() != 5 || sha((lines.join("\n") + "\n").as_bytes()) != expected {
        return Err("unrecognized peer layout");
    }
    let mut keys: [String; 5] = Default::default();
    for l in lines {
        let mut x = l.split_whitespace();
        let dev = x.next().ok_or("dev")?;
        let k = x.next().ok_or("peer")?;
        if k.len() != 44
            || !k.is_ascii()
            || !k.ends_with('=')
            || !k[..43]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
        {
            return Err("peer form");
        }
        let nets = x
            .flat_map(|b| b.split(','))
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>();
        let site = |n: u8| nets.iter().any(|z| **z == format!("198.18.{n}.0/24"));
        let primary = [3, 4, 5, 30, 40, 50].into_iter().any(site);
        let i = match dev {
            SHARED if site(5) => 2,
            SHARED if !primary && nets.len() == 2 && has(e5, k) && !has(f50, k) => 0,
            SHARED if !primary && nets.len() == 2 && has(f50, k) && !has(e5, k) => 1,
            SECOND if site(3) && !site(4) => 3,
            SECOND if site(4) && !site(3) => 4,
            _ => return Err("unknown role"),
        };
        if !keys[i].is_empty() || keys.iter().any(|q| q == k) {
            return Err("ambiguous key");
        }
        keys[i] = k.to_string();
    }
    if keys.iter().any(String::is_empty) {
        return Err("missing role");
    }
    Ok(keys)
}
fn columns(s: &str, count: usize) -> R<Map<(&str, &str), Vec<&str>>> {
    let mut out = Map::new();
    for l in s.lines() {
        let mut w = l.split_whitespace();
        let d = w.next().ok_or("no iface")?;
        let k = w.next().ok_or("no key")?;
        let v = w.collect::<Vec<_>>();
        if v.len() != count || out.insert((d, k), v).is_some() {
            return Err("bad columns");
        }
    }
    if out.len() != 5 {
        return Err("unexpected peers");
    }
    Ok(out)
}
fn num(v: &str) -> R<u64> {
    v.parse().map_err(|_| "counter")
}
fn parse(keys: &[String; 5], transfer: &str, hs: &str, ka: &str) -> R<[Peer; 5]> {
    let tr = columns(transfer, 2)?;
    let h = columns(hs, 1)?;
    let a = columns(ka, 1)?;
    let mut p = [Peer::default(); 5];
    for (i, key) in keys.iter().enumerate() {
        let q = (if i < 3 { SHARED } else { SECOND }, key.as_str());
        let data = tr.get(&q).ok_or("tx peer")?;
        let k = a.get(&q).ok_or("ka peer")?[0];
        p[i] = Peer {
            rx: num(data[0])?,
            tx: num(data[1])?,
            hs: num(h.get(&q).ok_or("hs peer")?[0])?,
            ka: if k == "off" {
                0
            } else {
                k.parse().map_err(|_| "ka")?
            },
        };
    }
    Ok(p)
}
fn values(dev: &str, s: &str) -> R<Stats> {
    let v = s
        .lines()
        .filter_map(|l| l.trim().split_once(':'))
        .find(|(name, _)| *name == dev)
        .ok_or("dev counters")?
        .1;
    let fields = v.split_whitespace().collect::<Vec<_>>();
    if fields.len() != 16 {
        return Err("bad counters");
    }
    Ok(Stats {
        tx_drop: num(fields[11])?,
        rx_drop: num(fields[3])?,
        errors: num(fields[2])?.saturating_add(num(fields[10])?),
    })
}
fn id(dev: &str) -> R<u32> {
    let v = read(&format!("/sys/class/net/{dev}/ifindex"), 32)?;
    v.trim()
        .parse::<u32>()
        .ok()
        .filter(|x| *x > 0)
        .ok_or("ifindex")
}
fn core(at: u64, ts: u64) -> Option<(bool, bool)> {
    let s = read("/tmp/u60-m4/now.json", 32768).ok()?;
    let v = serde_json::from_str::<serde_json::Value>(&s).ok()?;
    let a = &v["sample"];
    let c = &a["core"];
    if v["schema"] != 4
        || at.checked_sub(a["at"].as_u64()?)? > 26
        || ts.checked_sub(a["tick"].as_u64()?)? > 26
    {
        return None;
    }
    let sites = c["sites"].as_array()?;
    let good = sites.len() == 3
        && sites.iter().all(|x| {
            x["verified"] == "ok"
                && x["wg"] == "ok"
                && x["path"] == "wg"
                && x["ts"] == "ok"
                && x["switch"] == false
        });
    let guard = c["guards"] == 9
        && c["layout"] == "ok"
        && c["wan"] == "ok"
        && c["proxy"] == "ok"
        && c["dns"] == "ok"
        && a["flow"]["listeners"] == "ok";
    Some((good, guard))
}
pub fn capture() -> R<Snapshot> {
    let ts = tick()?;
    let ids = [id(SHARED)?, id(SECOND)?];
    let first = read(SYNC, 4096)?;
    let orig = read("backup/wg-u60-f50", 4096)?;
    let current = hash_file(F50, 4096)?;
    if sha(first.as_bytes()) != SYNC_HASH
        || sha(orig.as_bytes()) != OLD
        || ![OLD, NEW].contains(&current.as_str())
    {
        return Err("source drift");
    }
    let sub = first
        .split_once("sync_e5() {")
        .and_then(|(_, z)| z.split_once("\n}"))
        .ok_or("role source")?
        .0;
    let allow = read("backup/allowed", 128)?;
    let keys = mapping(
        &show("allowed-ips")?,
        allow.split_whitespace().next().ok_or("hash")?,
        sub,
        &orig,
    )?;
    let tr = show("transfer")?;
    let dev = read("/proc/net/dev", 131072)?;
    let peers = parse(
        &keys,
        &tr,
        &show("latest-handshakes")?,
        &show("persistent-keepalive")?,
    )?;
    let stats = [values(SHARED, &dev)?, values(SECOND, &dev)?];
    let end = tick()?;
    let at = wall()?;
    if ids != [id(SHARED)?, id(SECOND)?]
        || end.saturating_sub(ts) > 2
        || peers.iter().any(|v| v.hs > at)
    {
        return Err("unstable sample");
    }
    let (site_ok, guard_ok) = core(at, end).unwrap_or_default();
    let demand = enabled("demand");
    Ok(Snapshot {
        data: Sample {
            at,
            tick: end,
            ids,
            stats,
            peers,
            site_ok,
            guard_ok,
            demand,
        },
        mobile: [keys[0].clone(), keys[1].clone()],
    })
}
pub fn enabled(name: &str) -> bool {
    let path = format!("{ROOT}/{name}");
    std::fs::symlink_metadata(&path).is_ok_and(|f| {
        f.file_type().is_file() && f.uid() == 0 && f.mode() & 0o777 == 0o600 && f.nlink() == 1
    }) && read(&path, 16).is_ok_and(|v| v == "enabled\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_separate_rx_tx() {
        let x = values(SHARED, "wg-u60: 9 12 8 5 0 0 0 0 20 0 1 17 0 0 0 0\n").unwrap();
        assert!(x.tx_drop == 17 && x.rx_drop == 5 && x.errors == 9);
    }
    #[test]
    fn shape() {
        let keys: [String; 5] = std::array::from_fn(|v| {
            format!("{}=", ((b'A' + v as u8) as char).to_string().repeat(43))
        });
        let mut rows = String::new();
        for (i, k) in keys.iter().enumerate() {
            let net = match i {
                0 => "a b",
                1 => "c d",
                2 => "198.18.5.0/24",
                3 => "198.18.3.0/24",
                _ => "198.18.4.0/24",
            };
            rows += &format!("{} {k} {net}\n", if i < 3 { SHARED } else { SECOND });
        }
        let digest = |s: &str| {
            let mut s = s.lines().collect::<Vec<_>>();
            s.sort();
            sha((s.join("\n") + "\n").as_bytes())
        };
        let run = |s: &str| mapping(s, &digest(s), &keys[0], &keys[1]);
        assert!(run(&rows).is_ok());
        assert!(run(&rows.replace("a b", "a 198.18.5.0/24")).is_err());
        assert!(mapping(&rows, "unapproved", &keys[0], &keys[1]).is_err());
        assert!(mapping(&rows, &digest(&rows), &keys[1], &keys[1]).is_err());
        assert!(columns("x y 8\nx y 3\n", 1).is_err());
    }
}
