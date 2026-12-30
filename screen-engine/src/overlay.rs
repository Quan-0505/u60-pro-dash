use crate::navigation::Back;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent {
    Power,
    PowerMenu,
    Activity,
    Unlock,
    Editor,
    Edit,
    Choice,
    Confirm,
    Page,
}

/// Snapshot at event dispatch. Lock/PIN come from the security controller, not the last painted frame.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Layers {
    pub asleep: bool,
    pub locked: bool,
    pub pin: bool,
    pub power: bool,
    pub editor: bool,
    pub choice: bool,
    pub confirm: bool,
    pub wifi: bool,
    pub message: bool,
}

impl Layers {
    pub fn allows(self, event: Intent) -> bool {
        use Intent::*;
        if matches!(event, Power | Activity) {
            return true;
        }
        !self.asleep
            && (!(self.pin || self.locked) || matches!(event, Unlock | PowerMenu))
            && (!self.power || event == PowerMenu)
            && (!self.editor || event == Editor)
            && (!self.choice || event == Choice)
            && (!self.confirm || matches!(event, Confirm | Edit | Editor))
    }

    pub fn blocks_compositor(self) -> bool {
        self.asleep
            || self.pin
            || self.power
            || self.editor
            || self.choice
            || self.confirm
            || self.wifi
            || self.message
    }

    pub fn allows_shade(self) -> bool {
        !self.locked && !self.blocks_compositor()
    }

    pub fn back(self, feature: bool) -> Back {
        if self.wifi {
            Back::CollapseWifi
        } else if self.message {
            Back::DismissMessage
        } else if feature {
            Back::FeatureDetail
        } else {
            Back::Page
        }
    }

    pub fn power_effect(self, event: PowerEvent, busy: bool) -> PowerEffect {
        use PowerEffect::*;
        match event {
            PowerEvent::Timeout if self.asleep => Ignore,
            PowerEvent::Timeout => Sleep,
            PowerEvent::Cancel | PowerEvent::Short if self.power && !busy => HideMenu,
            PowerEvent::Cancel => Ignore,
            PowerEvent::Short if self.power => Ignore,
            PowerEvent::Short if self.asleep => Wake,
            PowerEvent::Short => Sleep,
            PowerEvent::Long if self.asleep && !busy => WakeAndShowMenu,
            PowerEvent::Long if self.asleep => Wake,
            PowerEvent::Long if !busy => ShowMenu,
            PowerEvent::Long => Ignore,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerEvent {
    Short,
    Long,
    Timeout,
    Cancel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerEffect {
    Ignore,
    Sleep,
    Wake,
    WakeAndShowMenu,
    ShowMenu,
    HideMenu,
}

pub fn timeout_due(seconds: u16, elapsed: Duration) -> bool {
    seconds != 0 && elapsed.as_secs() >= u64::from(seconds)
}

pub const HOLD: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnlockEffect {
    Ignore,
    PromptPin,
    Unlock,
}

pub fn release(
    locked: bool,
    pin_enabled: bool,
    inside: bool,
    held: Option<Duration>,
) -> UnlockEffect {
    if !locked || !inside || held.is_none_or(|elapsed| elapsed < HOLD) {
        UnlockEffect::Ignore
    } else if pin_enabled {
        UnlockEffect::PromptPin
    } else {
        UnlockEffect::Unlock
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_modal_intersections_have_the_same_input_permissions() {
        use Intent::*;
        for mask in 0..512 {
            let bit = |index: usize| mask & (1_i32 << index) != 0;
            let layers = Layers {
                asleep: bit(0),
                locked: bit(1),
                pin: bit(2),
                power: bit(3),
                editor: bit(4),
                choice: bit(5),
                confirm: bit(6),
                wifi: bit(7),
                message: bit(8),
            };
            for (event, forbidden) in [
                (Power, 0),
                (Activity, 0),
                (PowerMenu, 0b1110001),
                (Unlock, 0b1111001),
                (Editor, 0b0101111),
                (Edit, 0b0111111),
                (Choice, 0b1011111),
                (Confirm, 0b0111111),
                (Page, 0b1111111),
            ] {
                assert_eq!(
                    layers.allows(event),
                    mask & forbidden == 0,
                    "{mask} {event:?}"
                );
            }
            assert_eq!(layers.allows_shade(), mask == 0);
            assert_eq!(layers.blocks_compositor(), mask & !2 != 0);
        }
    }

    #[test]
    fn back_dismisses_transient_views_before_popping_history() {
        let mut layers = Layers {
            wifi: true,
            message: true,
            ..Default::default()
        };
        assert_eq!(layers.back(true), Back::CollapseWifi);
        layers.wifi = false;
        assert_eq!(layers.back(true), Back::DismissMessage);
        layers.message = false;
        assert_eq!(layers.back(true), Back::FeatureDetail);
        assert_eq!(layers.back(false), Back::Page);
    }

    #[test]
    fn power_buttons_and_timeout_never_unlock() {
        use PowerEffect::*;
        use PowerEvent::*;
        let mut layers = Layers::default();
        assert!(!timeout_due(0, Duration::MAX));
        assert!(!timeout_due(15, Duration::from_millis(14999)));
        assert!(timeout_due(15, Duration::from_secs(15)));
        assert_eq!(layers.power_effect(Short, false), Sleep);
        assert_eq!(layers.power_effect(Long, false), ShowMenu);
        layers.power = true;
        for key in [Short, Cancel] {
            assert_eq!(layers.power_effect(key, false), HideMenu);
            assert_eq!(layers.power_effect(key, true), Ignore);
        }
        assert_eq!(layers.power_effect(Timeout, false), Sleep);
        layers = Layers {
            locked: true,
            asleep: true,
            ..Default::default()
        };
        assert_eq!(layers.power_effect(Timeout, false), Ignore);
        assert_eq!(layers.power_effect(Short, false), Wake);
        assert_eq!(layers.power_effect(Long, false), WakeAndShowMenu);
        assert!(!layers.allows(Intent::Unlock));
    }

    #[test]
    fn unlock_requires_completion_and_pin_if_enabled() {
        use UnlockEffect::*;
        assert_eq!(release(true, false, true, None), Ignore);
        assert_eq!(
            release(true, false, true, Some(HOLD - Duration::from_nanos(1))),
            Ignore
        );
        assert_eq!(release(true, false, false, Some(HOLD)), Ignore);
        assert_eq!(release(false, true, true, Some(HOLD)), Ignore);
        assert_eq!(release(true, true, true, Some(HOLD)), PromptPin);
        assert_eq!(release(true, false, true, Some(HOLD)), Unlock);
    }
}
