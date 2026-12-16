//! Local numeric WG endpoint comparison only. No DNS, active probes or setters.
//! Membership checked against the same U60 M4.1 allowlist and role assignment.
//! In-memory comparisons are cleared after gaps. Nothing identifying goes to disk.
use std::{
    net::SocketAddr,
    process::{Command, Stdio},
};
use u60_watch::{digest, pin, text, R};
const SHARED: &str = "wg-u60";
const SECOND: &str = "wg_u60";
pub const ORDER: [&str; 5] = ["e5", "f50", "5", "3", "4"];
fn show(field: &str) -> R<String> {
    if !matches!(field, "allowed-ips" | "endpoints") {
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
    if lines.len() != 5 || digest((lines.join("\n") + "\n").as_bytes()) != expected {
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

pub type Endpoints = [Option<SocketAddr>; 5];
fn parse(keys: &[String; 5], raw: &str) -> R<Endpoints> {
    let mut seen = [false; 5];
    let mut out = [None; 5];
    for line in raw.lines() {
        let mut p = line.split_whitespace();
        let dev = p.next().ok_or("device")?;
        let k = p.next().ok_or("peer")?;
        let i = keys.iter().position(|v| v == k).ok_or("mapping")?;
        if dev != if i < 3 { SHARED } else { SECOND } || seen[i] {
            return Err("layout");
        }
        seen[i] = true;
        let v = p.next().ok_or("endpoint")?;
        if v != "(none)" {
            out[i] = Some(v.parse().map_err(|_| "format")?)
        }
        if p.next().is_some() {
            return Err("extra");
        }
    }
    if seen.contains(&false) {
        return Err("incomplete");
    }
    Ok(out)
}
pub fn sample() -> R<Endpoints> {
    pin(
        "/data/owrt-root/usr/bin/wg",
        "UNPROVISIONED_WG_TOOL",
        400000,
    )?;
    let first = text("/data/scripts/wg-u60-endpoint-sync", 4096)?;
    let other = text("/data/scripts/wg-u60-f50", 4096)?;
    if digest(first.as_bytes())
        != "UNPROVISIONED_ENDPOINT_SYNC"
        || digest(other.as_bytes())
            != "UNPROVISIONED_PEER_SCRIPT"
    {
        return Err("identity");
    }
    let sub = first
        .split_once("sync_e5() {")
        .and_then(|(_, z)| z.split_once("\n}"))
        .ok_or("role")?
        .0;
    let allowed = text("/data/u60-m41/backup/allowed", 128)?;
    let keys = mapping(
        &show("allowed-ips")?,
        allowed.split_whitespace().next().ok_or("digest")?,
        sub,
        &other,
    )?;
    parse(&keys, &show("endpoints")?)
}
pub fn change(a: Option<SocketAddr>, b: Option<SocketAddr>) -> Option<&'static str> {
    match (a, b) {
        (None, Some(_)) => Some("known"),
        (Some(_), None) => Some("cleared"),
        (Some(x), Some(y)) if x.ip() != y.ip() => Some("address"),
        (Some(x), Some(y)) if x.port() != y.port() => Some("port"),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_edges() {
        let x = Some("[2001:db8::1]:123".parse().unwrap());
        let y = Some("[2001:db8::1]:777".parse().unwrap());
        let z = Some("[2001:db8::2]:123".parse().unwrap());
        assert_eq!(change(x, x), None);
        assert_eq!(change(x, y), Some("port"));
        assert_eq!(change(x, z), Some("address"));
        assert_eq!(change(None, x), Some("known"));
        assert_eq!(change(x, None), Some("cleared"));
    }
    #[test]
    fn reject_inconsistent_peer() {
        let keys = std::array::from_fn(|i| format!("test{i}"));
        let p="wg-u60 test0 (none)\nwg-u60 test1 [2001:db8::1]:1\nwg-u60 test2 192.0.2.2:1\nwg_u60 test3 (none)\nwg_u60 test4 (none)";
        assert!(parse(&keys, p).is_ok());
        for bad in [
            p.replace("test3", "test0"),
            p.replace("test0", "test6"),
            p.replace("wg_u60", "wg-u60"),
            p.replace("192.0.2.2", "invalid"),
        ] {
            assert!(parse(&keys, &bad).is_err())
        }
    }
}
