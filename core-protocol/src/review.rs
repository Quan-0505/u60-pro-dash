//! Bounded, versioned presentation. Screen receives no archive, event log or peer fields.
use crate::{
    policy::*,
    projection::{aligned, fresh},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub const HOURS: [u64; 4] = [1, 6, 24, 48];
#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub site: u8,
    pub bins: String,
    pub changed: u32,
    pub logged: u32,
    pub verified: u32,
    pub trips: u32,
    pub last: Option<u64>,
    pub last_to: u8,
    pub tail: u8,
    pub since: Option<u64>,
    pub as_of: u64,
}
#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Totals {
    pub all: u64,
    pub e5: u64,
    pub f50: u64,
    pub shared_tx: u64,
    pub shared_rx: u64,
    pub primary_tx: u64,
    pub primary_rx: u64,
    pub unknown: u64,
    pub missing: u32,
}
#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub hours: u64,
    pub minutes: u32,
    pub first: u64,
    pub last: u64,
    pub rows: [Row; 3],
    pub drops: Totals,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub version: u8,
    pub at: u64,
    pub tick: u64,
    pub core: u64,
    pub logged: u64,
    pub peers: Option<u64>,
    pub windows: [Window; 4],
}
impl Report {
    pub fn current(&self, at: u64, tick: u64) -> bool {
        self.valid()
            && aligned(self.at, self.tick, at, tick)
            && fresh(Some(self.at), at, REVIEW_TTL)
            && fresh(Some(self.core), at, CORE_TTL)
    }

    pub fn valid(&self) -> bool {
        if self.version != REVIEW_VERSION
            || self.at > 9_007_199_254_740_991
            || self.core < 1_700_000_000
            || !fresh(Some(self.core), self.at, ROUTE_TTL)
            || !fresh(Some(self.logged), self.at, HEARTBEAT_TTL)
            || self
                .peers
                .is_some_and(|p| !fresh(Some(p), self.at, PEER_TTL))
        {
            return false;
        }
        self.windows.iter().zip(HOURS).all(|(w, h)| {
            let d = &w.drops;
            let low = self.core / 60 * 60 + 60 - h * 3600;
            w.hours == h
                && w.minutes > 0
                && w.minutes as u64 <= h * 60
                && w.first >= low
                && w.first <= w.last
                && w.last == self.core
                && d.all <= 9_007_199_254_740_991
                && d.missing <= w.minutes
                && d.e5.checked_add(d.f50).is_some_and(|v| v <= d.shared_tx)
                && [
                    d.shared_tx,
                    d.shared_rx,
                    d.primary_tx,
                    d.primary_rx,
                    d.unknown,
                ]
                .into_iter()
                .try_fold(0u64, u64::checked_add)
                    == Some(d.all)
                && w.rows.iter().enumerate().all(|(i, r)| {
                    r.site as usize == i + 3
                        && r.bins.len() == 60
                        && r.bins.bytes().all(|c| b"-wtgWT".contains(&c))
                        && r.verified <= r.changed
                        && r.verified <= r.logged
                        && r.trips <= r.verified / 2
                        && r.last.is_some() == (r.verified > 0)
                        && r.last.is_none_or(|v| v >= low && v <= w.last)
                        && ((r.last_to == 0) == r.last.is_none())
                        && r.last_to <= 2
                        && r.tail <= 2
                        && r.as_of == w.last
                        && r.since.is_none_or(|v| {
                            v >= low && v <= r.as_of && r.tail > 0 && v >= r.last.unwrap_or(0)
                        })
                })
        })
    }
}
pub fn screen(r: &Report, view: &Value) -> Option<Value> {
    let rows = &r.windows[3].rows;
    let core = view["sampled"]["core"].as_u64()?;
    if r.core != core || view["protected"] != true || !r.valid() {
        return None;
    }
    let mut start = 0;
    let mut last = None;
    let mut selected = 0;
    let mut to = 0;
    for (i, x) in rows.iter().enumerate() {
        let v = &view["sites"][i];
        if v["site"] != x.site
            || v["current"] != true
            || x.tail == 0
            || v["path"] != if x.tail == 1 { "wg" } else { "ts" }
        {
            return None;
        }
        start = start.max(x.since?);
        if x.last > last {
            last = x.last;
            selected = x.site;
            to = x.last_to;
        }
    }
    Some(json!({"as_of":r.core,"last":last,"site":selected,"to":to,"since":start}))
}

/// Never attach a raw history to a screen view or a different core sample.
pub fn attach(base: &mut Value, report: &Report) {
    if base["view"]["surface"] == "web"
        && base["view"]["sampled"]["core"] == report.core
        && report.valid()
    {
        if let Ok(history) = serde_json::to_value(report) {
            base["review"] = history;
        }
    } else if base["surface"] == "screen"
        && let Some(summary) = screen(report, base)
    {
        base["review"] = summary;
    }
}
