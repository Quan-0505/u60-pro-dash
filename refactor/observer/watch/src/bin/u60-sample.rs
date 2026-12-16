//! M1.1 independent local controller reader. Never writes a policy or tests a URL.
#[path = "../observe.rs"]
mod observe;
#[path = "../source.rs"]
mod source;
use observe::{reduce, Memory};
use source::collect;
use std::time::Instant;
use u60_watch::*;

fn check() -> R<()> {
    pin(
        "/usr/bin/curl",
        "UNPROVISIONED_CURL",
        400000,
    )?;
    private(OLD)
}
fn run() -> R<()> {
    identity()?;
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        return Err("mode");
    }
    let prod = match args[0].as_str() {
        "--run" => true,
        "--compare" | "--shadow" => false,
        _ => return Err("mode"),
    };
    check()?;
    let _guard = lock(if prod { "sample" } else { "shadow" })?;
    let mut mem = Memory::default();
    let mut next = 0;
    let mut last_move = 0;
    let mut salt = bytes("/proc/sys/kernel/random/boot_id", 128)?;
    if salt.len() < 24 {
        return Err("boot");
    }
    while !stopping() {
        if prod && !enabled("sample") {
            break;
        }
        let tick = mono();
        let moved = text("/tmp/u60-online/status", 8192)
            .ok()
            .and_then(|t| {
                field(t.lines().next()?, "address_change_at")?
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or(0);
        if moved > last_move {
            if next > 0 && within(wall(), moved, 15) {
                next = next.min(tick + 4)
            }
            last_move = moved;
        }
        if tick < next {
            wait(tick + 1);
            continue;
        }
        let t = Instant::now();
        let mut input = collect();
        let v = reduce(&mut mem, &mut input, wall(), tick, &salt);
        let mut detail = v.detail;
        detail["elapsed_ms"] = serde_json::json!(t.elapsed().as_millis());
        if !prod {
            if args[0] == "--compare" {
                // Only consumed by a private in-device parity check. No controller bodies or names.
                println!("{}", v.compat)
            } else {
                println!("{detail}")
            }
            break;
        }
        if stopping() || !enabled("sample") {
            break;
        }
        let ready = detail["state"] == "ok";
        let sample = number(&detail["at"]);
        let body = format!(
            "sampled={sample} mode=passive\n{}\n",
            v.compat
                .lines()
                .map(|line| line.split(" selection_sig=").next().unwrap_or(""))
                .collect::<Vec<_>>()
                .join("\n")
        );
        put("/tmp/u60-online/proxy", body.as_bytes(), false)?;
        save(PROXY, &detail, false)?;
        if mem.issue_seen {
            save("/tmp/u60-m42/recent.json", &mem.issues, false)?;
        }
        next = tick + if ready { 60 } else { 20 };
    }
    salt.fill(0);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("u60-sample: {e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
#[path = "../sample_tests.rs"]
mod tests;
