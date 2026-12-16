//! Debug-only adapter for fresh, isolated test namespaces. No release entry.
use super::*;
use input::Sample;
pub fn run(argv: &[String]) -> R<()> {
    if argv.len() != 4
        || std::fs::read_link("/proc/1/ns/net").map_err(|_| "init")?
            == std::fs::read_link("/proc/self/ns/net").map_err(|_| "netns")?
    {
        return Err("not isolated");
    }
    let id = unsafe { libc::if_nametoindex(c"m41hub".as_ptr()) };
    if id == 0 {
        return Err("no test hub");
    }
    let k = std::io::stdin()
        .lines()
        .next()
        .ok_or("empty")?
        .map_err(|_| "key")?;
    let role = match argv[2].as_str() {
        "e5" => 0,
        "f50" => 1,
        _ => return Err("role"),
    };
    let hot = match argv[3].as_str() {
        "authenticated" => true,
        "silent" => false,
        _ => return Err("action"),
    };
    let mut e = Engine::new(1, VecDeque::new());
    for n in 1..=14 {
        let mut s = Sample {
            site_ok: true,
            guard_ok: true,
            demand: true,
            at: 1000 + n * 4,
            tick: n * 4,
            ..Sample::default()
        };
        s.peers[role].ka = if hot { IDLE } else { ONLINE };
        if n == 14 && hot {
            s.peers[role].rx = 32;
            s.peers[role].hs = s.at;
        }
        if let Some(ka) = policy::intent(&e.step(s), role) {
            keepalive::set(id, &k, ka)?;
            println!("{ka}");
            return Ok(());
        }
    }
    Err("no decision")
}
