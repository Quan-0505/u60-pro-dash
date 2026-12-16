//! Keep the existing 3 failures / 2 recoveries contract. Never use cached
//! backup health to authorize a switch. No privileged operations in this file.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Streak {
    pub bad: u8,
    pub good: u8,
}
impl Streak {
    pub fn advance(self, success: bool) -> Self {
        if success {
            Self {
                bad: 0,
                good: self.good.saturating_add(1).min(2),
            }
        } else {
            Self {
                good: 0,
                bad: self.bad.saturating_add(1).min(3),
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Plan {
    pub backup: bool,
    pub reason: &'static str,
}
pub fn plan(old: bool, streak: Streak, ts: Option<bool>, safe: bool) -> Plan {
    let (backup, reason) = if !safe {
        (old, "safety")
    } else if old {
        if streak.good >= 2 {
            (false, "recovered")
        } else if streak.good > 0 && ts == Some(false) {
            (false, "recovery_fast")
        } else if ts != Some(true) {
            (
                true,
                if ts.is_none() {
                    "no_backup"
                } else {
                    "both_down"
                },
            )
        } else if streak.good > 0 {
            (true, "wait_return")
        } else {
            (true, "backup")
        }
    } else if streak.bad == 0 {
        (false, "primary")
    } else if streak.bad < 3 {
        (false, "threshold")
    } else if ts == Some(true) {
        (true, "failover")
    } else if ts == Some(false) {
        (false, "both_down")
    } else {
        (false, "no_backup")
    };
    Plan { backup, reason }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timing() {
        let mut s = Streak::default();
        for i in 1..=10 {
            s = s.advance(false);
            assert_eq!(plan(false, s, Some(true), true).backup, i >= 3);
            assert!(!plan(false, s, None, true).backup);
            assert!(!plan(false, s, Some(false), true).backup);
        }
        s = s.advance(true);
        assert!(plan(true, s, Some(true), true).backup);
        assert!(!plan(true, s, Some(false), true).backup);
        assert!(!plan(true, s.advance(true), Some(true), true).backup);
        assert_eq!(s.advance(false), Streak { bad: 1, good: 0 });
    }
    #[test]
    fn complete_matrix() {
        for old in [false, true] {
            for ts in [None, Some(false), Some(true)] {
                for bits in 0..256 {
                    let mut s = Streak::default();
                    for i in 0..8 {
                        s = s.advance((bits & (1 << i)) != 0);
                        assert_eq!(plan(old, s, ts, false).backup, old);
                        let p = plan(old, s, ts, true);
                        if old && !p.backup {
                            assert!(s.good == 2 || s.good > 0 && ts == Some(false))
                        }
                        if !old && p.backup {
                            assert_eq!((s.bad, ts), (3, Some(true)))
                        }
                        if s.bad > 0 && ts != Some(true) {
                            assert_eq!(p.backup, old)
                        }
                    }
                }
            }
        }
    }
}
