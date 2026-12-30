//! Ten-second observations, minute summaries, ten-minute segments.
//! A missing observation is an explicit gap, never an inferred recovery.
use crate::{observer::*, policy::OBSERVER_SCHEMA};
use serde::{Deserialize, Serialize};

pub const PERIOD: u64 = 600;
pub const KEEP: u64 = 48 * 3600;
pub const SLOTS: u64 = KEEP / PERIOD + 1;
pub const MAX_BYTES: usize = 160 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub t: u64,
    pub paths: [Path; 3],
    pub issues: Vec<Issue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http: Option<[Option<u16>; 3]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Minute {
    pub t: u64,
    pub end: u64,
    pub n: u8,
    pub dbm: Option<i16>,
    pub sinr: Option<f32>,
    pub down: Option<u64>,
    pub up: Option<u64>,
    pub retries: Option<u64>,
    pub sent: Option<u64>,
    pub wg_drops: Option<u64>,
    pub errors: Option<u64>,
    pub edges: Vec<Edge>,
}
fn add(acc: &mut Option<u64>, val: Option<u64>) {
    if let Some(v) = val {
        *acc = Some(acc.unwrap_or(0).saturating_add(v))
    }
}
impl Minute {
    fn push(&mut self, s: &Sample, issues: &[Issue]) {
        if self.n == 0 {
            self.t = s.at
        }
        self.end = s.at;
        self.n += 1;
        if let Some(r) = s.radio {
            self.dbm = Some(self.dbm.unwrap_or(r.dbm).min(r.dbm));
            if let Some(x) = r.sinr {
                self.sinr = Some(self.sinr.unwrap_or(x).min(x))
            }
        }
        let f = &s.flow;
        if let (Some(d), Some(dt)) = (f.wan, f.elapsed.filter(|dt| *dt > 0)) {
            self.down = self.down.max(Some(d.down / dt));
            self.up = self.up.max(Some(d.up / dt));
            add(&mut self.errors, Some(d.errors));
        }
        add(&mut self.retries, f.retrans);
        add(&mut self.sent, f.sent);
        if let (Some(a), Some(b)) = (f.wg3_4, f.wg5) {
            add(&mut self.wg_drops, Some(a.drops.saturating_add(b.drops)))
        }
        let paths = s.core.sites.map(|v| v.path);
        let http = s
            .business
            .as_ref()
            .and_then(|v| v.age.map(|_| v.rows.map(|r| r.http)));
        if self
            .edges
            .last()
            .is_none_or(|v| v.paths != paths || v.issues != issues || v.http != http)
        {
            self.edges.push(Edge {
                t: s.at,
                paths,
                issues: issues.to_vec(),
                http,
            });
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    pub schema: u8,
    pub slot: u64,
    pub minutes: Vec<Minute>,
}
impl Segment {
    pub fn new(at: u64) -> Self {
        Self {
            schema: OBSERVER_SCHEMA,
            slot: at / PERIOD,
            minutes: vec![],
        }
    }
    pub fn valid(&self) -> bool {
        let mut prev = None;
        self.schema == OBSERVER_SCHEMA
            && !self.minutes.is_empty()
            && self.minutes.len() <= 10
            && self.minutes.iter().all(|m| {
                let sorted = prev.is_none_or(|p| p < m.t / 60);
                prev = Some(m.t / 60);
                sorted
                    && m.t / PERIOD == self.slot
                    && m.t <= m.end
                    && m.t / 60 == m.end / 60
                    && (1..=12).contains(&m.n)
                    && m.edges.first().is_some_and(|e| e.t == m.t)
                    && m.edges.len() <= m.n as usize
                    && m.edges.windows(2).all(|p| p[0].t < p[1].t)
                    && m.edges.iter().all(|e| {
                        e.t <= m.end
                            && e.issues.len() <= 40
                            && e.issues.iter().all(|i| i.s <= 5 && (1..=3).contains(&i.l))
                    })
            })
    }
    pub fn push(&mut self, s: &Sample, issues: &[Issue]) -> bool {
        if s.at / PERIOD != self.slot || issues.len() > 40 {
            return false;
        }
        if self.minutes.last().is_some_and(|m| m.end >= s.at) {
            return false;
        }
        if self.minutes.last().is_none_or(|m| m.t / 60 != s.at / 60) {
            self.minutes.push(Minute::default())
        }
        if let Some(m) = self.minutes.last_mut().filter(|m| m.n < 12) {
            m.push(s, issues);
            true
        } else {
            false
        }
    }
    pub fn last(&self) -> u64 {
        self.minutes.last().map_or(0, |m| m.end)
    }
}
/// Prefer the most complete segment, regardless of a read racing a flush.
pub fn merge(v: &mut std::collections::BTreeMap<u64, Segment>, s: Segment, now: u64) -> bool {
    if !s.valid() || s.last() > now {
        return false;
    }
    if s.last() < now.saturating_sub(KEEP) {
        return true;
    }
    if v.get(&s.slot).is_none_or(|old| old.last() < s.last()) {
        v.insert(s.slot, s);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn point(at: u64) -> Sample {
        Sample {
            at,
            ..Sample::default()
        }
    }
    #[test]
    fn recovery_is_observed() {
        let mut seg = Segment::new(1200);
        let i = Issue {
            k: Kind::WgLoss,
            s: 3,
            l: 2,
        };
        for (t, v) in [
            (1201, false),
            (1211, true),
            (1221, true),
            (1231, false),
            (1241, true),
            (1261, false),
        ] {
            assert!(seg.push(&point(t), if v { std::slice::from_ref(&i) } else { &[] }));
        }
        assert!(seg.valid());
        assert_eq!(seg.minutes.len(), 2);
        assert_eq!(
            seg.minutes[0].edges.iter().map(|v| v.t).collect::<Vec<_>>(),
            [1201, 1211, 1231, 1241]
        );
        assert!(!seg.push(&point(1200), &[]));
        assert!(!seg.push(&point(1800), &[]));
    }
    #[test]
    fn two_days_rolling() {
        let mut map = std::collections::BTreeMap::new();
        let mut slots = vec![None; SLOTS as usize];
        for n in 1..=490 {
            let t = PERIOD * n;
            let mut seg = Segment::new(t);
            for i in 0..60 {
                assert!(seg.push(&point(t + 10 * i), &[]))
            }
            assert!(seg.valid());
            assert!(serde_json::to_vec(&seg).unwrap().len() < MAX_BYTES);
            slots[(n % SLOTS) as usize] = Some(seg);
        }
        let now = 490 * PERIOD + 590;
        for s in slots.into_iter().flatten() {
            assert!(merge(&mut map, s, now))
        }
        assert_eq!(map.len(), 289);
        assert_eq!(
            map.values()
                .flat_map(|s| &s.minutes)
                .filter(|m| m.t >= now - KEEP)
                .count(),
            2880
        );
    }
    #[test]
    fn no_rollback_or_malformed_merge() {
        let mut map = std::collections::BTreeMap::new();
        let mut a = Segment::new(1200);
        assert!(!merge(&mut map, a.clone(), 1200));
        a.push(&point(1200), &[]);
        let b = a.clone();
        a.push(&point(1210), &[]);
        assert!(!merge(&mut map, a.clone(), 1209));
        assert!(merge(&mut map, a, 1220));
        assert!(merge(&mut map, b, 1220));
        assert_eq!(map[&2].last(), 1210);
        let mut bad = map[&2].clone();
        bad.minutes[0].edges[0].t += 1;
        assert!(!merge(&mut map, bad, 1220));
        assert!(
            serde_json::from_str::<Segment>(r#"{"schema":4,"slot":2,"minutes":[],"key":"x"}"#)
                .is_err()
        );
    }
}
