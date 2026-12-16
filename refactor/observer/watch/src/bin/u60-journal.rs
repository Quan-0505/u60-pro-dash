//! A local, decision-free timeline. It has no remote request path, mutations
//! of network state or access to packet payloads.
#[path = "../endpoints.rs"]
mod endpoints;
#[path = "../feeds.rs"]
mod feeds;
#[path = "../import.rs"]
mod import;
#[path = "../ledger.rs"]
mod ledger;
use ledger::{allowed, decode, encode, Book, Track, KEEP};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{Duration, Instant};
use u60_watch::*;

const DISK: &str = "/data/u60-m42/archive/timeline.json";
const LIVE: &str = "/tmp/u60-m42/log.json";
const STATUS: &str = "/tmp/u60-m42/heartbeat.json";
const MAX: usize = 1300000;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {
    schema: u8,
    at: u64,
    tick: u64,
    started: u64,
    n: u64,
    serial: u64,
    ok: bool,
    archive: bool,
    checkpoint: u64,
    stored: u64,
    bad: Vec<String>,
    imported: [usize; 4],
    writes: u64,
}
fn disk() -> R<(Book, u64)> {
    match std::fs::symlink_metadata(DISK) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((Book::default(), 0)),
        Ok(_) => decode(&bytes(DISK, MAX)?),
        _ => Err("storage"),
    }
}
fn build() -> R<(Track, [usize; 4], u64)> {
    let (book, old) = disk()?;
    let t = wall();
    let mut a = Track::with(book, t);
    let data = import::seed(&mut a, t);
    a.book.push(
        t,
        "m42",
        "start",
        "system",
        "none",
        if old > 0 { "restart" } else { "first" },
        0,
    );
    if old != 0 && t.abs_diff(old) > 15 {
        a.book.push(
            t,
            "m42",
            "gap",
            "system",
            "none",
            if old > t { "clock" } else { "interval" },
            t.abs_diff(old),
        )
    }
    Ok((a, data, old))
}
fn run() -> R<()> {
    let _lock = lock("journal")?;
    let (mut a, imported, mut checkpoint) = build()?;
    let mut n = 0u64;
    let started = wall();
    let mut published = None;
    let (mut stored, mut due, mut writes, mut archive) = (0, 0, 0, true);
    while enabled("journal") && enabled("sample") && !stopping() {
        let tick = mono();
        let t = wall();
        feeds::poll(&mut a, t, tick);
        n += 1;
        let now = wall();
        let serial = a.book.serial;
        if published != Some(serial) {
            put(LIVE, &encode(&a.book, now)?, false)?;
            published = Some(serial)
        }
        if needs_save(tick, due, serial, stored) {
            archive = put(DISK, &encode(&a.book, now)?, true).is_ok();
            if archive {
                stored = serial;
                checkpoint = now;
                writes += 1;
            }
            due = tick + if archive { 600 } else { 60 };
        }
        let status = Status {
            schema: 42,
            started,
            at: now,
            tick,
            n,
            serial,
            archive,
            stored,
            checkpoint,
            imported,
            writes,
            ok: a.faults.is_empty(),
            bad: a.faults.iter().cloned().collect(),
        };
        save(STATUS, &status, false)?;
        wait(tick + 4);
    }
    if n > 0 && stored != a.book.serial {
        put(DISK, &encode(&a.book, wall())?, true)?
    }
    Ok(())
}
fn needs_save(tick: u64, due: u64, serial: u64, stored: u64) -> bool {
    serial != stored && tick >= due
}
fn check_disk() -> R<()> {
    let (b, c) = disk()?;
    if c == 0 {
        return Err("no checkpoint");
    }
    let (live, _) = decode(&bytes(LIVE, MAX)?)?;
    let now = wall();
    let mut n = 0;
    for e in b
        .events
        .iter()
        .filter(|e| within(now, e.t, KEEP) && e.t >= live.since)
    {
        if live.events.binary_search(e).is_err() {
            return Err("conflict");
        }
        n += 1;
    }
    println!(
        "PASS checkpoint {c}, matching records {n}, stored {}, live {}, active retention 48h",
        b.events.len(),
        live.events.len()
    );
    Ok(())
}
fn report() -> R<()> {
    if !enabled("journal") || !enabled("sample") {
        return Err("disabled");
    }
    for _ in 0..3 {
        let h: Status = serde_json::from_slice(&bytes(STATUS, 8192)?).map_err(|_| "status")?;
        let (mut book, _) = decode(&bytes(LIVE, MAX)?)?;
        if h.serial != book.serial {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        }
        let at = wall();
        let up = mono();
        if h.schema != 42
            || !within(at, h.at, 18)
            || !within(up, h.tick, 18)
            || h.bad.len() > 16
            || h.bad
                .iter()
                .any(|q| !allowed(q, "links proxy endpoints m2 mesh core overlay keeper peers"))
        {
            return Err("stale");
        }
        book.expire(at);
        let proxy = object(PROXY, 32768)
            .ok()
            .and_then(|x| feeds::clean_proxy(&x, at, up));
        println!(
            "{}",
            json!({"schema":42,"at":at,"health":h,"events":book.events,"evicted":book.evicted,"since":book.since,"proxy":proxy})
        );
        return Ok(());
    }
    Err("updating")
}
fn preview() -> R<()> {
    let start = Instant::now();
    let (mut a, counts, _) = build()?;
    feeds::poll(&mut a, wall(), mono());
    let (checked, _) = decode(&encode(&a.book, wall())?)?;
    let mut kinds = std::collections::BTreeMap::new();
    for e in &checked.events {
        *kinds
            .entry(format!("{}.{}", e.src, e.kind))
            .or_insert(0usize) += 1
    }
    println!(
        "{}",
        json!({"ms":start.elapsed().as_millis(),"imported":counts,"kinds":kinds,"count":checked.events.len(),"bad":a.faults})
    );
    if !a.faults.is_empty() {
        return Err("source unavailable");
    }
    Ok(())
}
fn entry() -> R<()> {
    identity()?;
    private("/data/u60-m42/archive")?;
    let arg: Vec<_> = std::env::args().skip(1).collect();
    if arg.len() != 1 {
        return Err("argument");
    }
    match arg[0].as_str() {
        "--run" => run(),
        "--report" => report(),
        "--verify" => check_disk(),
        "--preview" => preview(),
        _ => Err("mode"),
    }
}
fn main() {
    if let Err(e) = entry() {
        eprintln!("u60-journal: {e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
#[path = "../journal_tests.rs"]
mod tests;
