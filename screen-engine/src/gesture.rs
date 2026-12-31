pub const HOME: i32 = 1;
pub const LOCK: i32 = 3;
pub const SHADE: i32 = 4;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ignore,
    Page(i32),
    Open(&'static str),
    Classic,
    Theme,
    Wallpaper,
    Brightness(i32),
    WifiCode,
    WifiKey,
    WifiBand,
}
/// Decode a *completed* gesture, never execute commands on press or cancel.
pub fn action(page: i32, x: i32, y: i32, dx: i32, dy: i32) -> Action {
    use Action::*;
    if !matches!(page, 0..=2 | 4) || !(0..320).contains(&x) || !(0..480).contains(&y) {
        return Ignore;
    }
    let (ax, ay) = (dx.unsigned_abs(), dy.unsigned_abs());
    if page == SHADE {
        if dy <= -45 && ay > ax {
            return Page(HOME);
        }
        if (96..=146).contains(&y) && ay < 28 {
            return Brightness(
                (10 + (x.saturating_add(dx).clamp(46, 256) - 46) * 90 / 210).clamp(10, 100),
            );
        }
        if ax > 17 || ay > 17 {
            return Ignore;
        }
        return match y {
            32..=90 => match x {
                10..=66 => Open("mobile-data"),
                71..=127 => Open("quick-controls"),
                132..=188 => Open("usb"),
                193..=249 => Theme,
                254..=310 => Open("screen-prefs"),
                _ => Ignore,
            },
            185..=248 => Open("proxy-groups"),
            253..=316 => Open("tailscale-network"),
            321..=384 => Wallpaper,
            389..=452 if x < 160 => Open("manage"),
            389..=452 => Classic,
            453.. => Page(HOME),
            _ => Ignore,
        };
    }
    if y < 76 && dy >= 45 && ay > ax {
        return Page(SHADE);
    }
    if ax >= 45 && ax > ay {
        return Page((page + if dx < 0 { 1 } else { 2 }) % 3);
    }
    if dy <= -65 && ay > ax {
        return Open("manage");
    }
    if ax > 17 || ay > 17 {
        return Ignore;
    }
    if y < 28 {
        return Page(SHADE);
    }
    if y >= 456 {
        return Page(if x < 145 {
            0
        } else if x > 175 {
            2
        } else {
            1
        });
    }
    match page {
        HOME => match y {
            34..=124 => Page(0),
            132..=250 => Open("traffic"),
            258..=338 if x < 160 => Open("usage"),
            258..=338 => Open("clients"),
            346..=454 => Open("battery-details"),
            _ => Ignore,
        },
        0 => match y {
            34..=141 => Open("signal-live"),
            150..=208 if x < 110 => Open("neighbors"),
            150..=208 if x < 210 => Open("nr-bands"),
            150..=208 => Open("quick-controls"),
            216..=279 => Open("carriers"),
            288..=351 => Open("mobile"),
            360..=423 => Open("tailscale-network"),
            _ => Ignore,
        },
        2 => match y {
            66..=213 if x < 128 => WifiCode,
            130..=159 => WifiKey,
            160..=208 => WifiBand,
            66..=213 => Open("wifi-master"),
            222..=286 => Open("clients"),
            294..=358 => Open("wifi"),
            366..=430 => Open("guest"),
            _ => Ignore,
        },
        _ => Ignore,
    }
}

pub fn pulls_bar(dx: f32, dy: f32) -> bool {
    (dy >= 34.0 && dy.abs() > dx.abs()) || (dx.abs() <= 16.0 && dy.abs() <= 16.0)
}

/// The control center floats above the route stack. Its return surface is a carousel
/// slot, never a second instance of the page underneath it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Deck {
    page: i32,
    home: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    OpenShade,
    CloseShade,
    Glide(f32),
    None,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            page: HOME,
            home: HOME,
        }
    }
}

impl Deck {
    pub fn page(self) -> i32 {
        self.page
    }
    pub fn home(self) -> i32 {
        self.home
    }

    pub fn select(&mut self, page: i32, subpage: bool, offset: f32) -> Motion {
        let previous = self.page;
        if page == SHADE {
            self.page = SHADE;
            return Motion::OpenShade;
        }
        if !(0..=2).contains(&page) {
            return Motion::None;
        }
        self.page = if previous == SHADE && subpage {
            self.home
        } else {
            page
        };
        self.home = self.page;
        if previous == SHADE {
            Motion::CloseShade
        } else if self.page != previous && offset.abs() < 1.0 {
            Motion::Glide(if (previous + 1) % 3 == page {
                280.0
            } else {
                -280.0
            })
        } else {
            Motion::None
        }
    }

    /// Following any control-center shortcut dismisses the shade back to its
    /// underlying carousel slot so the destination subpage stays unobstructed.
    pub fn follow_link(&mut self, _subpage: bool) -> bool {
        if self.page != SHADE {
            return false;
        }
        self.page = self.home;
        true
    }

    pub fn accepts(self, subpage: bool, rendered: i32) -> bool {
        (!subpage || self.page == SHADE) && self.page == rendered
    }
}

fn damp_snappy(cur: f32, target: f32, alpha: f32, min_step: f32) -> (f32, bool) {
    let diff = target - cur;
    if diff.abs() <= 1.2 {
        (target, false)
    } else {
        let step = diff * alpha;
        let step = if step.abs() < min_step {
            min_step.min(diff.abs()).copysign(diff)
        } else {
            step
        };
        let next = cur + step;
        if (target - next).abs() <= 1.2 || (target - next).signum() != diff.signum() {
            (target, false)
        } else {
            (next, true)
        }
    }
}

fn sheet_step(cur: f32, target: f32, fscale: f32) -> (f32, bool) {
    // Matches 7.3.9 ui_main.c brisk ~110ms slide-in / slide-out and crisp spring-back.
    if (target - cur).abs() <= 1.5 {
        return (target, false);
    }
    if target < -10.0 {
        let prog = (-cur / 480.0).clamp(0.0, 1.0);
        let next = cur - (68.0 + prog * 34.0) * fscale;
        if next <= target + 8.0 {
            (target, false)
        } else {
            (next, true)
        }
    } else {
        let dist = target - cur;
        let next = if dist.abs() > 160.0 {
            let prog = ((cur + 480.0) / 480.0).clamp(0.0, 1.0);
            cur + (68.0 + prog * 34.0) * fscale
        } else {
            let step = (dist * 0.44).abs().max(22.0).min(dist.abs()) * fscale;
            cur + step.min(dist.abs()).copysign(dist)
        };
        if (target - next).abs() <= 1.5 || (target - next).signum() != dist.signum() {
            (target, false)
        } else {
            (next, true)
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Animation {
    scale: f32,
    page: f32,
    subpage: f32,
}

impl Animation {
    pub fn new(dt: f32) -> Self {
        let dt = dt.clamp(0.004, 0.034);
        Self {
            scale: dt / 0.016,
            page: 1.0 - (-dt * 26.0).exp(),
            subpage: 1.0 - (-dt * 28.0).exp(),
        }
    }
    pub fn carousel(self, cur: f32) -> (f32, bool) {
        damp_snappy(cur, 0.0, self.page, 10.0 * self.scale)
    }
    pub fn sheet(self, cur: f32, target: f32) -> (f32, bool) {
        sheet_step(cur, target, self.scale)
    }
    pub fn subpage(self, cur: f32, target: f32) -> (f32, bool) {
        damp_snappy(cur, target, self.subpage, 8.0 * self.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_carousel_slot_preserves_nested_shade_return() {
        for slot in 0..=2 {
            let mut deck = Deck::default();
            deck.select(slot, false, 2.0);
            for _ in 0..3 {
                assert_eq!(deck.select(SHADE, true, 0.0), Motion::OpenShade);
                assert!(!deck.accepts(true, slot));
                assert!(deck.accepts(true, SHADE));
                assert_eq!(deck.select(HOME, true, 0.0), Motion::CloseShade);
                assert_eq!(deck.page(), slot);
                assert!(!deck.accepts(true, slot));
                assert!(deck.accepts(false, slot));
            }
            deck.select(SHADE, false, 0.0);
            assert!(deck.follow_link(false));
            assert_eq!(deck.page(), slot);
            assert!(!deck.accepts(true, SHADE));
            assert!(!deck.accepts(true, slot));
            assert!(deck.accepts(false, slot));
            assert!(!deck.follow_link(true));
            assert_eq!(deck.select(SHADE, true, 0.0), Motion::OpenShade);
            assert!(deck.follow_link(true));
            assert_eq!(deck.page(), slot);
            assert!(!deck.follow_link(true));
            deck.select(SHADE, false, 0.0);
            deck.select(HOME, false, 0.0);
            assert_eq!(deck.page(), HOME);
        }
    }

    #[test]
    fn home_shade_shortcut_dismisses_shade_and_returns_cleanly_to_origin_slot() {
        for slot in 0..=2 {
            let mut deck = Deck::default();
            deck.select(slot, false, 2.0);
            assert_eq!(deck.select(SHADE, false, 0.0), Motion::OpenShade);
            assert!(deck.follow_link(false));
            assert_eq!(deck.page(), slot);
            assert_eq!(deck.home(), slot);
            assert!(!deck.accepts(true, SHADE));
            assert!(!deck.accepts(true, slot));
            assert!(deck.accepts(false, slot));

            assert_eq!(deck.select(SHADE, true, 0.0), Motion::OpenShade);
            assert!(deck.accepts(true, SHADE));
            assert_eq!(deck.select(HOME, true, 0.0), Motion::CloseShade);
            assert_eq!(deck.page(), slot);
            assert!(!deck.accepts(true, SHADE));
            assert!(deck.accepts(false, slot));
        }
    }

    #[test]
    fn closed_shade_rejects_stale_shade_input_and_preserves_dismiss_threshold() {
        for slot in 0..=2 {
            let mut deck = Deck::default();
            deck.select(slot, false, 2.0);
            assert!(!deck.accepts(false, SHADE));
            assert!(!deck.accepts(true, SHADE));
            assert!(!deck.follow_link(false));
            assert!(!deck.follow_link(true));
            assert_ne!(deck.select(HOME, false, 2.0), Motion::CloseShade);
        }
        assert_eq!(action(SHADE, 160, 300, 0, -45), Action::Page(HOME));
        assert_eq!(action(SHADE, 160, 300, 0, -44), Action::Ignore);
    }

    #[test]
    fn gestures_at_boundaries_are_not_confused_with_shortcuts() {
        assert!(pulls_bar(16., 16.));
        assert!(!pulls_bar(16.1, 16.));
        assert!(pulls_bar(-33., 34.));
        assert!(!pulls_bar(34., 34.));
        assert_eq!(action(HOME, 10, 75, 44, 45), Action::Page(SHADE));
        assert_eq!(action(HOME, 10, 76, 44, 45), Action::Ignore);
        assert_eq!(action(SHADE, 48, 112, i32::MAX, 0), Action::Brightness(100));
        assert_eq!(action(SHADE, 48, 112, i32::MIN, 0), Action::Brightness(10));
        assert_eq!(action(SHADE, 48, 112, 0, -45), Action::Page(HOME));
        assert_eq!(action(LOCK, 160, 150, 0, -200), Action::Ignore);
        let mut deck = Deck::default();
        assert_eq!(deck.select(2, false, 0.0), Motion::Glide(280.0));
        assert_eq!(deck.select(1, false, 0.0), Motion::Glide(-280.0));
        assert_eq!(deck.select(0, false, 1.0), Motion::None);
        assert_eq!(deck.select(LOCK, false, 0.0), Motion::None);
        assert_eq!(deck.page(), 0);
    }

    #[test]
    fn animations_settle_exactly_with_or_without_delayed_frames() {
        for dt in [0., 0.004, 1.0 / 60., 0.034, 2.] {
            let step = Animation::new(dt);
            for target in [-480., 0.] {
                let mut cur = if target < 0. { 16. } else { -480. };
                for _ in 0..64 {
                    (cur, _) = step.sheet(cur, target);
                }
                assert_eq!(step.sheet(cur, target), (target, false));
            }
            let mut x = 319.0;
            let mut sx = -44.;
            for _ in 0..64 {
                (x, _) = step.carousel(x);
                (sx, _) = step.subpage(sx, 0.);
            }
            assert_eq!((x, sx), (0., 0.));
        }
    }
}
