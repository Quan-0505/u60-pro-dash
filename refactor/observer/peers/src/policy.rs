use crate::input::{Peer, Sample, Stats};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
pub const IDLE: u16 = 600;
pub const ONLINE: u16 = 25;
pub const PERIOD: u64 = 4;
pub const MAX_GAP: u64 = 8;
pub const QUIET: u64 = 240;
pub const WARM: u64 = 48;
pub const RETENTION: u64 = 48 * 3600;
pub const LIMIT: usize = 4096;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Unknown,
    Primary,
    Active,
    Grace,
    Quiet,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct View {
    pub state: State,
    pub pure: u32,
    pub last_rx: Option<u64>,
    pub age: Option<u64>,
}
#[derive(Default, Clone, Copy)]
struct Track {
    pure: u32,
    last_sent: Option<u64>,
    last_rx: Option<u64>,
    since: u64,
}
impl Track {
    fn update(&mut self, p: Peer, prev: Option<Peer>, now: u64) {
        let Some(a) = prev else {
            *self = Self {
                since: now,
                ..Self::default()
            };
            return;
        };
        let tx = p.tx - a.tx;
        if p.rx != a.rx || p.hs != a.hs {
            self.last_rx = Some(now);
            self.pure = 0;
            self.last_sent = None;
            return;
        }
        if tx > 0 {
            // Pure 148-byte counters are a signal, never packet inspection.
            let chained = self.last_sent.is_some_and(|x| now - x <= 10);
            if !chained {
                self.pure = 0
            }
            if tx == 148 || tx == 296 {
                self.pure = self.pure.saturating_add((tx / 148) as u32)
            } else {
                self.pure = 0
            }
            self.last_sent = Some(now)
        }
    }
    fn show(self, i: usize, s: &Sample) -> View {
        let p = s.peers[i];
        let age = (p.hs != 0).then(|| s.at.saturating_sub(p.hs));
        let last_rx = self.last_rx.map(|q| s.tick.saturating_sub(q));
        let fresh = age.is_some_and(|v| v <= 180) || last_rx.is_some_and(|v| v <= 180);
        let state = if i >= 2 {
            State::Primary
        } else if !matches!(p.ka, ONLINE | IDLE) {
            State::Unknown
        } else if fresh {
            State::Active
        } else if s.tick - self.since < WARM
            || age.is_some_and(|v| v < QUIET)
            || last_rx.is_some_and(|v| v < QUIET)
        {
            State::Grace
        } else {
            State::Quiet
        };
        View {
            state,
            pure: self.pure,
            last_rx,
            age,
        }
    }
    fn eligible(self, v: &View, now: u64) -> bool {
        v.state == State::Quiet
            && v.pure >= 20
            && self
                .last_sent
                .is_some_and(|t| (1..=10).contains(&(now - t)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Unknown,
    E5,
    F50,
    Gap,
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub at: u64,
    pub kind: Kind,
    pub primary_tx: u64,
    pub primary_rx: u64,
    pub shared_tx: u64,
    pub shared_rx: u64,
    pub burst: u32,
}
impl Event {
    pub fn valid(&self) -> bool {
        let single = self.shared_tx == 1
            && self.shared_rx == 0
            && self.primary_tx == 0
            && self.primary_rx == 0;
        let none = self.shared_tx == 0
            && self.shared_rx == 0
            && self.primary_tx == 0
            && self.primary_rx == 0;
        self.at > 0
            && match self.kind {
                Kind::Gap => none && self.burst == 0,
                Kind::Unknown => !none && self.burst == 0,
                _ => single && self.burst >= 20,
            }
    }
}
struct Pending {
    at: u64,
    tick: u64,
    possible: [bool; 2],
    p: [Peer; 2],
    burst: [u32; 2],
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Now {
    pub schema: u32,
    pub from: u64,
    pub serial: u64,
    pub s: Sample,
    pub view: [View; 5],
    pub checking: bool,
    pub count: u64,
    pub boot_sample: u64,
}
pub struct Engine {
    prev: Option<Sample>,
    tr: [Track; 5],
    pending: Option<Pending>,
    pub events: VecDeque<Event>,
    pub from: u64,
    pub serial: u64,
    pub count: u64,
    pub start: u64,
}
impl Engine {
    pub fn prev_pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn new(from: u64, events: VecDeque<Event>) -> Self {
        Self {
            prev: None,
            tr: Default::default(),
            pending: None,
            events,
            from,
            serial: 0,
            count: 0,
            start: 0,
        }
    }
    pub fn expire(&mut self, at: u64) {
        let min = at.saturating_sub(RETENTION);
        while self.events.front().is_some_and(|x| x.at < min) || self.events.len() > LIMIT {
            if let Some(q) = self.events.pop_front() {
                self.from = self.from.max(q.at);
                self.serial += 1
            }
        }
        self.from = self.from.max(min)
    }
    fn push(&mut self, e: Event) {
        if self.from > e.at || self.events.back().is_some_and(|v| v.at > e.at) {
            self.events.clear();
            self.from = e.at
        }
        self.events.push_back(e);
        self.serial += 1
    }
    pub fn gap(&mut self, at: u64) {
        if at == 0 {
            return;
        }
        if at < self.from {
            self.from = at;
            self.events.clear();
            self.serial += 1
        }
        if let Some(p) = self.pending.take() {
            self.finalize(p, None)
        }
        if self.events.back().is_none_or(|x| x.kind != Kind::Gap) {
            self.push(Event {
                at,
                kind: Kind::Gap,
                ..Event::default()
            })
        }
        self.prev = None;
        self.tr = Default::default()
    }
    fn finalize(&mut self, p: Pending, i: Option<usize>) {
        let kind = match i {
            Some(0) => Kind::E5,
            Some(1) => Kind::F50,
            _ => Kind::Unknown,
        };
        if let Some(index) = i {
            self.tr[index].pure = 0;
            self.tr[index].last_sent = None;
        }
        self.push(Event {
            at: p.at,
            kind,
            shared_tx: 1,
            burst: i.map_or(0, |n| p.burst[n]),
            ..Event::default()
        })
    }
    fn pending(&mut self, s: &Sample, new_drops: bool) {
        let Some(mut p) = self.pending.take() else {
            return;
        };
        for i in 0..2 {
            if s.peers[i] != p.p[i] {
                p.possible[i] = false
            }
        }
        if new_drops
            || !s.site_ok
            || !s.guard_ok
            || s.tick - p.tick > 17
            || s.peers[2].hs == 0
            || s.at.saturating_sub(s.peers[2].hs) > 210
        {
            self.finalize(p, None)
        } else if s.tick - p.tick >= 12 {
            let i = match p.possible {
                [true, false] => Some(0),
                [false, true] => Some(1),
                _ => None,
            };
            self.finalize(p, i)
        } else {
            self.pending = Some(p)
        }
    }
    pub fn step(&mut self, s: Sample) -> Now {
        self.count += 1;
        if self.start == 0 {
            self.start = s.at
        }
        if self.prev.is_some_and(|a| !continuous(a, s)) {
            self.gap(s.at)
        }
        for (i, tr) in self.tr.iter_mut().enumerate() {
            tr.update(s.peers[i], self.prev.map(|x| x.peers[i]), s.tick)
        }
        let view: [View; 5] = std::array::from_fn(|i| self.tr[i].show(i, &s));
        if let Some(a) = self.prev {
            let overlap = self.pending.is_some();
            let (x, y) = (sub(a.stats[0], s.stats[0]), sub(a.stats[1], s.stats[1]));
            let any = x.tx_drop != 0 || x.rx_drop != 0 || y.tx_drop != 0 || y.rx_drop != 0;
            self.pending(&s, any);
            if any {
                let live5 = s.peers[2].hs > 0 && s.at - s.peers[2].hs <= 210;
                let allow = !overlap
                    && live5
                    && s.site_ok
                    && s.guard_ok
                    && a.site_ok
                    && a.guard_ok
                    && x.tx_drop == 1
                    && x.rx_drop == 0
                    && x.errors == 0
                    && y.tx_drop == 0
                    && y.rx_drop == 0
                    && y.errors == 0;
                let possible = std::array::from_fn(|i| self.tr[i].eligible(&view[i], s.tick));
                if allow && possible.iter().any(|x| *x) {
                    self.pending = Some(Pending {
                        at: s.at,
                        tick: s.tick,
                        possible,
                        p: [s.peers[0], s.peers[1]],
                        burst: [view[0].pure, view[1].pure],
                    })
                } else {
                    self.push(Event {
                        at: s.at,
                        kind: Kind::Unknown,
                        shared_tx: x.tx_drop,
                        shared_rx: x.rx_drop,
                        primary_tx: y.tx_drop,
                        primary_rx: y.rx_drop,
                        burst: 0,
                    })
                }
            }
        }
        self.expire(s.at);
        self.prev = Some(s);
        Now {
            schema: 41,
            from: self.from,
            serial: self.serial,
            s,
            view,
            checking: self.pending.is_some(),
            count: self.count,
            boot_sample: self.start,
        }
    }
}
fn sub(a: Stats, b: Stats) -> Stats {
    Stats {
        tx_drop: b.tx_drop - a.tx_drop,
        rx_drop: b.rx_drop - a.rx_drop,
        errors: b.errors - a.errors,
    }
}
fn continuous(a: Sample, b: Sample) -> bool {
    let dt = b.tick.saturating_sub(a.tick);
    a.ids == b.ids
        && b.at > a.at
        && (1..=MAX_GAP).contains(&dt)
        && dt.abs_diff(b.at - a.at) <= 2
        && a.stats
            .iter()
            .zip(b.stats)
            .all(|(x, y)| x.rx_drop <= y.rx_drop && x.tx_drop <= y.tx_drop && x.errors <= y.errors)
        && a.peers
            .iter()
            .zip(b.peers)
            .all(|(x, y)| x.rx <= y.rx && x.tx <= y.tx && x.hs <= y.hs)
}
pub fn intent(n: &Now, index: usize) -> Option<u16> {
    if index >= 2 || !n.s.site_ok || !n.s.guard_ok || !n.s.demand {
        return None;
    }
    match (n.view[index].state, n.s.peers[index].ka) {
        (State::Active, IDLE) => Some(ONLINE),
        (State::Quiet, ONLINE) => Some(IDLE),
        _ => None,
    }
}
