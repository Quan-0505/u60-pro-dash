use super::*;
use input::Sample;
use policy::{intent, Kind, State};
fn s(n: u64) -> Sample {
    let mut x = Sample {
        at: 100000 + n * 4,
        tick: n * 4,
        ids: [11, 12],
        site_ok: true,
        guard_ok: true,
        demand: true,
        ..Sample::default()
    };
    for i in 0..5 {
        x.peers[i].ka = ONLINE;
        if i >= 2 {
            x.peers[i].hs = x.at - 10
        }
    }
    x
}
fn new() -> Engine {
    Engine::new(100000, Default::default())
}
fn drive(roles: usize, offender: Option<usize>, drops: u64, primary: bool) -> Engine {
    let mut e = new();
    for n in 0..=24 {
        let mut a = s(n);
        for (i, p) in a.peers.iter_mut().enumerate().take(roles) {
            p.tx = 148
                * if Some(i) == offender || offender.is_none() {
                    n.min(20)
                } else {
                    n
                };
        }
        if n >= 21 {
            a.stats[usize::from(primary)].tx_drop = drops
        }
        e.step(a);
    }
    assert!(!e.prev_pending());
    assert_eq!(e.events.len(), 1);
    assert!(e.events[0].valid());
    e
}
#[test]
fn no_backfill() {
    let mut e = new();
    let mut a = s(0);
    a.stats[0].tx_drop = 123;
    e.step(a);
    assert!(e.events.is_empty());
}
#[test]
fn mobile_evidence() {
    let a = drive(2, Some(0), 1, false);
    assert_eq!(a.events[0].kind, Kind::E5);
    let b = drive(2, Some(1), 1, false);
    assert_eq!(b.events[0].kind, Kind::F50);
    assert_eq!(a.events[0].burst, 20);
}
#[test]
fn ambiguous_not_attributed() {
    for e in [
        drive(0, None, 1, false),
        drive(2, None, 1, false),
        drive(2, Some(1), 1, true),
        drive(2, Some(0), 2, false),
    ] {
        assert_eq!(e.events[0].kind, Kind::Unknown)
    }
}
#[test]
fn simultaneous_or_interrupted() {
    for f in 0..6 {
        let mut e = new();
        for n in 0..=25 {
            let mut a = s(n);
            a.peers[0].tx = n.min(20) * 148;
            if n >= 21 {
                a.stats[0].tx_drop = 1
            }
            match f {
                0 if n >= 22 => a.peers[0].rx = 1,
                1 if n == 21 => a.guard_ok = false,
                2 if n >= 22 => a.stats[0].tx_drop = 2,
                3 if n >= 21 => a.stats[1].rx_drop = 1,
                4 if n >= 22 => a.ids[0] += 1,
                5 if n >= 21 => a.stats[0].errors = 1,
                _ => (),
            }
            e.step(a);
        }
        assert!(e
            .events
            .iter()
            .all(|e| e.kind == Kind::Unknown || e.kind == Kind::Gap));
        assert_eq!(
            e.events.iter().map(|e| e.shared_tx).sum::<u64>(),
            if f == 2 { 2 } else { 1 }
        );
    }
}
#[test]
fn fresh_rx_delays_sleep() {
    let mut e = new();
    for i in 0..=76 {
        let mut a = s(i);
        if i >= 15 {
            a.peers[0].rx = 32
        }
        let b = e.step(a);
        if i < 12 || (15..75).contains(&i) {
            assert_eq!(intent(&b, 0), None)
        } else {
            assert_eq!(intent(&b, 0), Some(IDLE))
        }
    }
}
#[test]
fn only_two_mobiles() {
    let mut e = new();
    for n in 0..12 {
        e.step(s(n));
    }
    let mut b = e.step(s(12));
    for i in 0..2 {
        assert_eq!(intent(&b, i), Some(600))
    }
    for i in 2..9 {
        assert!(intent(&b, i).is_none())
    }
    b.s.guard_ok = false;
    assert!(intent(&b, 1).is_none());
    b.s.guard_ok = true;
    b.s.site_ok = false;
    assert!(intent(&b, 0).is_none());
    b.s.site_ok = true;
    b.s.demand = false;
    assert!(intent(&b, 0).is_none())
}
#[test]
fn rise_and_hysteresis() {
    let mut e = new();
    for i in 0..=70 {
        let mut a = s(i);
        a.peers[1].hs = 100000;
        a.peers[1].ka = if i <= 45 { IDLE } else { ONLINE };
        if i == 70 {
            a.peers[1].ka = IDLE;
            a.peers[1].rx = 100
        }
        let b = e.step(a);
        if i <= 45 || i == 70 {
            assert_eq!(intent(&b, 1), Some(ONLINE))
        } else if i < 60 {
            assert_eq!(b.view[1].state, State::Grace)
        } else {
            assert_eq!(intent(&b, 1), Some(IDLE))
        }
    }
}
#[test]
fn unknown_owner() {
    let mut e = new();
    for n in 0..20 {
        let mut a = s(n);
        a.peers[0].ka = 42;
        let q = e.step(a);
        assert!(intent(&q, 0).is_none());
    }
}
#[test]
fn reset_discontinuity() {
    for i in 0..4 {
        let mut e = new();
        let mut a = s(2);
        a.stats[0].tx_drop = 1;
        e.step(a);
        let mut b = s(3);
        b.stats[0].tx_drop = 2;
        match i {
            0 => b.ids[0] += 1,
            1 => b.tick += 1_000,
            2 => b.at -= 5,
            _ => b.stats[0].tx_drop = 0,
        }
        e.step(b);
        assert_eq!(e.events.len(), 1);
        assert_eq!(e.events[0].kind, Kind::Gap);
    }
}
#[test]
fn limited_retention() {
    let mut e = new();
    for i in 0..5000 {
        let mut a = s(i);
        a.stats[0].tx_drop = i;
        e.step(a);
    }
    assert_eq!(e.events.len(), LIMIT);
    assert!(history(&e).valid(s(5000).at));
    e.expire(s(5000).at + RETENTION + 100);
    assert!(e.events.is_empty())
}
#[test]
fn sanity_serialization() {
    let mut e = new();
    let a = e.step(s(1));
    let t = serde_json::to_string(&a).unwrap();
    assert!(!t.contains("key") && !t.contains("endpoint"));
    assert!(serde_json::from_str::<Now>(&t).is_ok());
}
#[test]
fn replay_synthetic_counters() {
    // Each offset models sampling at half the input rate, with distinct baselines.
    for offset in 0..=1 {
        let mut engine = Engine::new(1, Default::default());
        let mut first = None;
        let mut last = 0;
        for i in (offset..180).step_by(2) {
            let mut sample = s(i + 1);
            sample.stats[0].tx_drop = 10 + i / 16;
            first.get_or_insert(sample.stats[0].tx_drop);
            last = sample.stats[0].tx_drop;
            engine.step(sample);
        }
        let recorded = engine.events.iter().map(|e| e.shared_tx).sum::<u64>();
        assert_eq!(recorded + u64::from(engine.prev_pending()), last - first.unwrap());
        assert!(recorded > 0);
        assert!(engine.events.iter().all(|e| e.kind != Kind::F50));
    }
}
