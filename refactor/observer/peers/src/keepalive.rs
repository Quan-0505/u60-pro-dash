//! One narrowly scoped WireGuard netlink operation. No peer creation,
//! replacement, endpoint, address, route, key or interface operations.
use crate::R;
use std::{
    mem,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
};
const REQUEST: u16 = 1;
const ACK: u16 = 4;
const SET_DEVICE: u8 = 1;
const UPDATE_ONLY: u32 = 4;
const NESTED: u16 = 0x8000;
fn key_bytes(s: &str) -> R<[u8; 32]> {
    let chars = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut a = [0u8; 32];
    if s.len() != 44 || !s.ends_with('=') {
        return Err("key shape");
    }
    let (mut bits, mut count, mut i) = (0u32, 0u32, 0usize);
    for c in s.bytes().take(43) {
        let x = chars.iter().position(|b| *b == c).ok_or("key character")? as u32;
        bits = (bits << 6) | x;
        count += 6;
        if count >= 8 {
            count -= 8;
            a[i] = (bits >> count) as u8;
            i += 1
        }
    }
    if i != 32 || count != 2 || bits & 3 != 0 || a == [0; 32] {
        return Err("key encoding");
    }
    Ok(a)
}
fn push(buf: &mut Vec<u8>, kind: u16, value: &[u8]) {
    let n = value.len() + 4;
    buf.extend((n as u16).to_ne_bytes());
    buf.extend(kind.to_ne_bytes());
    buf.extend(value);
    buf.resize((buf.len() + 3) & !3, 0)
}
fn attr_payload(idx: u32, key: &str, ka: u16) -> R<Vec<u8>> {
    if idx == 0 || !matches!(ka, crate::policy::ONLINE | crate::policy::IDLE) {
        return Err("unsupported policy");
    }
    let mut peer = vec![];
    push(&mut peer, 1, &key_bytes(key)?);
    push(&mut peer, 3, &UPDATE_ONLY.to_ne_bytes());
    push(&mut peer, 5, &ka.to_ne_bytes());
    let mut list = vec![];
    push(&mut list, NESTED, &peer);
    let mut attrs = vec![];
    push(&mut attrs, 1, &idx.to_ne_bytes());
    push(&mut attrs, 8 | NESTED, &list);
    Ok(attrs)
}
fn u16at(b: &[u8], i: usize) -> u16 {
    u16::from_ne_bytes([b[i], b[i + 1]])
}
fn u32at(b: &[u8], i: usize) -> u32 {
    u32::from_ne_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn attrs(mut b: &[u8]) -> R<Vec<(u16, &[u8])>> {
    let mut out = vec![];
    while b.len() >= 4 {
        let len = u16at(b, 0) as usize;
        let n = (len + 3) & !3;
        if len < 4 || n > b.len() {
            return Err("bad netlink attribute");
        }
        out.push((u16at(b, 2), &b[4..len]));
        b = &b[n..];
    }
    if !b.is_empty() {
        return Err("bad padding");
    }
    Ok(out)
}
fn exchange(fd: RawFd, family: u16, seq: u32, cmd: u8, flags: u16, params: &[u8]) -> R<Vec<u8>> {
    let mut msg = Vec::with_capacity(20 + params.len());
    msg.extend(((20 + params.len()) as u32).to_ne_bytes());
    msg.extend(family.to_ne_bytes());
    msg.extend(flags.to_ne_bytes());
    msg.extend(seq.to_ne_bytes());
    msg.extend(0u32.to_ne_bytes());
    msg.extend([cmd, 1, 0, 0]);
    msg.extend(params);
    let mut nl: libc::sockaddr_nl = unsafe { mem::zeroed() };
    nl.nl_family = libc::AF_NETLINK as libc::sa_family_t;
    let mut size = mem::size_of_val(&nl) as libc::socklen_t;
    let n = unsafe {
        libc::sendto(
            fd,
            msg.as_ptr().cast(),
            msg.len(),
            0,
            (&nl as *const libc::sockaddr_nl).cast(),
            size,
        )
    };
    if n != msg.len() as isize {
        return Err("netlink send");
    }
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    if unsafe { libc::poll(&mut poll, 1, 1500) } != 1 || poll.revents & libc::POLLIN == 0 {
        return Err("kernel timeout");
    }
    let mut res = vec![0u8; 16384];
    let got = unsafe {
        libc::recvfrom(
            fd,
            res.as_mut_ptr().cast(),
            res.len(),
            libc::MSG_TRUNC | libc::MSG_DONTWAIT,
            (&mut nl as *mut libc::sockaddr_nl).cast(),
            &mut size,
        )
    };
    if got < 20
        || got as usize > res.len()
        || nl.nl_pid != 0
        || nl.nl_family != libc::AF_NETLINK as libc::sa_family_t
        || size as usize != mem::size_of_val(&nl)
    {
        return Err("kernel response");
    }
    let len = u32at(&res, 0) as usize;
    if len < 20 || len > got as usize || u32at(&res, 8) != seq {
        return Err("kernel framing");
    }
    res.truncate(len);
    if u16at(&res, 4) == libc::NLMSG_ERROR as u16 {
        if u32at(&res, 16) != 0 || flags & ACK == 0 {
            return Err("kernel declined");
        }
        return Ok(vec![]);
    }
    if flags & ACK != 0 || u16at(&res, 4) != family {
        return Err("missing ack");
    }
    Ok(res[20..].to_vec())
}
pub fn set(idx: u32, key: &str, ka: u16) -> R<()> {
    let body = attr_payload(idx, key, ka)?;
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_GENERIC,
        )
    };
    if fd < 0 {
        return Err("no netlink");
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut args = vec![];
    push(&mut args, 2, b"wireguard\0");
    let r = exchange(fd.as_raw_fd(), 0x10, 1, 3, REQUEST, &args)?;
    let a = attrs(&r)?;
    if !a.contains(&(2, &b"wireguard\0"[..])) {
        return Err("wrong family");
    }
    let family = a
        .iter()
        .find(|x| x.0 == 1 && x.1.len() == 2)
        .map(|v| u16at(v.1, 0))
        .filter(|v| *v > 0x10)
        .ok_or("unavailable")?;
    exchange(fd.as_raw_fd(), family, 2, SET_DEVICE, REQUEST | ACK, &body)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_payload() {
        let k = "B".repeat(42) + "A=";
        let b = attr_payload(77, &k, 600).unwrap();
        let p = attrs(&b).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0], (1, &77u32.to_ne_bytes()[..]));
        assert_eq!(p[1].0, NESTED | 8);
        let arr = attrs(p[1].1).unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0].0, NESTED);
        let peer = attrs(arr[0].1).unwrap();
        assert_eq!(peer.len(), 3);
        assert_eq!(peer[0].0, 1);
        assert_eq!(peer[0].1.len(), 32);
        assert_eq!(peer[1], (3, &4u32.to_ne_bytes()[..]));
        assert_eq!(peer[2], (5, &600u16.to_ne_bytes()[..]));
        for n in [0, 1, 21, 590, 65535] {
            assert!(attr_payload(5, &k, n).is_err())
        }
        assert!(attr_payload(0, &k, 25).is_err());
        assert!(attr_payload(4, "unknown", 25).is_err());
    }
    #[test]
    fn reject_malformed() {
        assert!(attrs(&[0, 0, 1, 1]).is_err());
        assert!(attrs(&[6, 0, 1, 1, 1, 1]).is_err());
        assert!(key_bytes(&("A".repeat(43) + "=")).is_err());
    }
}
