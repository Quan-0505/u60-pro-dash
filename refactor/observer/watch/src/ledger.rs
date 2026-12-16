//! A bounded event key consists entirely of known names and numeric counters.
//! We correlate clocks. A change in a companion sensor never proves causality.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use u60_watch::{digest, within, R};

pub const KEEP: u64 = 48 * 3600;
pub const CAP: usize = 4096;
pub const ISSUES:&str="sensor_gap core_stale mesh_stale route_safety site_unverified peer_quiet wg_loss wg_suspect ts_loss standby_stale dual_loss backup_active mobile_link address_unknown dns_listener weak_signal interface_errors link_change tcp_retries proxy_listener proxy_control proxy_stale service_auth service_limit service_block service_remote service_path service_mixed service_response multi_path upstream_possible proxy_possible sampler_legacy sampler_changed sampler_lock ledger_stale installer_reverted installer_changed config_drift ownership_unknown clock_gap storage_gap radio_unknown counter_reset";
const SOURCES: &str = "m1 m11 m2 m3 m4 m41 m42 wg";
const KINDS:&str="capture read retry flow choice pool wan dns path wg standby verify guard endpoint state keepalive write control drop gap business issue start feed service address";
const ROLES:&str="all e5 f50 3 4 5 ai general tg config proxies providers rules connections links proxy mesh core peers keeper endpoints business system m2 overlay";
const VALUES:&str="none baseline enabled disabled ok partial error unknown up down bad addressed bound check missing sampled attention observed healthy degraded fresh stale new restart clock interval timeout truncated empty oversize json null shape config auth server connect transport read spawn local http mapping roles unavailable complete available incomplete idle progress quiet reset new_rx tested failed wg ts primary backup other verified unverified active grace change tracked address port known cleared 25 600 gap unexpected changed current detected reader data route mapped full auth_required expected web_response access rate_limit remote_error redirect other_response connect_tls no_http restored resumed responsive control missing_field no_data recorded paused first stopped pending valid invalid armed suspended resumed_note system";
pub const RESULTS:&str="ok timeout connect transport empty truncated oversize missing json null shape config auth server read spawn local http";
pub fn allowed(s: &str, options: &str) -> bool {
    !s.is_empty() && s.len() <= 24 && options.split_ascii_whitespace().any(|o| o == s)
}
pub fn word<'a>(x: &'a str, domain: &str) -> &'a str {
    if allowed(x, domain) {
        x
    } else {
        "unknown"
    }
}

#[derive(Clone, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd, Debug)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub t: u64,
    pub src: String,
    pub kind: String,
    pub role: String,
    pub from: String,
    pub to: String,
    pub n: u64,
}
impl Event {
    pub fn valid(&self) -> bool {
        self.t >= 1700000000
            && allowed(&self.src, SOURCES)
            && allowed(&self.kind, KINDS)
            && allowed(&self.role, ROLES)
            && [&self.from, &self.to]
                .into_iter()
                .all(|v| allowed(v, VALUES) || self.kind == "issue" && allowed(v, ISSUES))
            && self.n <= 9_007_199_254_740_991
    }
}
#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub schema: u8,
    pub serial: u64,
    pub evicted: u64,
    pub since: u64,
    pub events: Vec<Event>,
}
impl Book {
    pub fn check(&self) -> bool {
        self.schema == 42
            && self.since > 0
            && self.events.len() <= CAP
            && self.events.iter().all(Event::valid)
            && self.events.windows(2).all(|p| p[0] < p[1])
    }
    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        t: u64,
        src: &str,
        kind: &str,
        role: &str,
        from: &str,
        to: &str,
        n: u64,
    ) {
        let e = Event {
            t,
            src: src.into(),
            kind: kind.into(),
            role: role.into(),
            from: from.into(),
            to: to.into(),
            n,
        };
        if !e.valid() || t < self.since {
            return;
        }
        if let Err(i) = self.events.binary_search(&e) {
            self.events.insert(i, e);
            self.serial = self.serial.saturating_add(1);
            if self.events.len() > CAP {
                self.since = self.events.remove(0).t.max(self.since);
                self.evicted += 1;
            }
        }
    }
    pub fn expire(&mut self, t: u64) {
        let threshold = t.saturating_sub(KEEP);
        let n = self.events.len();
        self.events.retain(|e| e.t >= threshold && e.t <= t);
        if n != self.events.len() {
            self.serial += 1
        }
        if self.since > t {
            self.since = threshold
        }
        self.since = self.since.max(threshold);
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileData {
    at: u64,
    book: Book,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Container {
    sum: String,
    record: FileData,
}
pub fn encode(book: &Book, t: u64) -> R<Vec<u8>> {
    if !book.check() {
        return Err("bad events");
    }
    #[derive(Serialize)]
    struct Row<'a> {
        at: u64,
        book: &'a Book,
    }
    #[derive(Serialize)]
    struct Outer<'a> {
        sum: String,
        record: Row<'a>,
    }
    let record = Row { at: t, book };
    let sum = digest(&serde_json::to_vec(&record).map_err(|_| "checksum")?);
    serde_json::to_vec(&Outer { sum, record }).map_err(|_| "encode")
}
pub fn decode(raw: &[u8]) -> R<(Book, u64)> {
    let x: Container = serde_json::from_slice(raw).map_err(|_| "parse")?;
    if x.sum != digest(&serde_json::to_vec(&x.record).map_err(|_| "checksum")?)
        || !x.record.book.check()
        || x.record
            .book
            .events
            .iter()
            .any(|e| !within(x.record.at, e.t, KEEP))
    {
        return Err("archive");
    }
    Ok((x.record.book, x.record.at))
}
#[derive(Default)]
pub struct Track {
    pub book: Book,
    last: BTreeMap<String, String>,
    pub issues: BTreeSet<(String, String)>,
    pub stamps: BTreeMap<String, u64>,
    pub frames: BTreeMap<String, u64>,
    pub faults: BTreeSet<String>,
    pub end: Option<crate::endpoints::Endpoints>,
    pub previous_clock: Option<(u64, u64)>,
}
impl Track {
    pub fn with(mut b: Book, t: u64) -> Self {
        b.schema = 42;
        b.expire(t);
        Self {
            book: b,
            ..Self::default()
        }
    }
    pub fn clock(&mut self, t: u64, u: u64) {
        self.book.expire(t);
        if let Some((prev, mono)) = self.previous_clock {
            let dt = u.saturating_sub(mono);
            let jump = t <= prev || dt == 0 || t.abs_diff(prev).abs_diff(dt) > 3;
            if jump || dt > 13 {
                self.book.push(
                    t,
                    "m42",
                    "gap",
                    "system",
                    "none",
                    if jump { "clock" } else { "interval" },
                    dt,
                );
                self.last.clear();
                self.issues.clear();
                self.end = None;
                self.stamps.clear();
                self.frames.clear();
            }
        }
        self.previous_clock = Some((t, u));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn note(
        &mut self,
        t: u64,
        src: &str,
        k: &str,
        who: &str,
        to: &str,
        n: u64,
        first_alert: bool,
    ) {
        let id = format!("{src}/{k}/{who}");
        let old = self.last.insert(id, to.into());
        if old.as_deref().is_some_and(|s| s != to) || old.is_none() && first_alert {
            self.book
                .push(t, src, k, who, old.as_deref().unwrap_or("none"), to, n);
        }
    }
    pub fn feed(&mut self, t: u64, k: &str, valid: bool) {
        if valid {
            self.faults.remove(k);
        } else {
            self.faults.insert(k.into());
        }
        self.note(
            t,
            "m42",
            "feed",
            k,
            if valid { "fresh" } else { "stale" },
            0,
            !valid,
        )
    }
    pub fn fresh(&mut self, id: &str, t: u64) -> bool {
        if t == 0 || self.frames.get(id).is_some_and(|&v| t <= v) {
            return false;
        }
        self.frames.insert(id.to_owned(), t);
        true
    }
    pub fn increment(&mut self, key: &str, v: u64) -> Option<u64> {
        self.stamps
            .insert(key.to_string(), v)
            .and_then(|old| v.checked_sub(old))
            .filter(|q| *q > 0)
    }
}
