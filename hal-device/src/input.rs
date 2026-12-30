use crate::{HEIGHT, WIDTH};
use anyhow::{Result, ensure};
use std::time::Duration;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Pressed(Position),
    Moved(Position),
    Released(Position),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Pointer(Pointer),
    CancelPointer,
    Power,
    PowerLong,
}

pub trait InputSource {
    fn power_held(&self) -> bool;
    fn wait(&mut self, timeout: Duration) -> Result<()>;
    fn read(&mut self) -> Result<Vec<Input>>;
}

#[derive(Clone, Copy)]
pub struct Calibration {
    x: (i32, i32),
    y: (i32, i32),
    rotate: bool,
}

impl Calibration {
    pub fn new(x: (i32, i32), y: (i32, i32), rotate: bool) -> Result<Self> {
        ensure!(x.1 > x.0 && y.1 > y.0, "invalid touch axis range");
        Ok(Self { x, y, rotate })
    }

    pub fn map(self, x: i32, y: i32) -> Position {
        fn scale(n: i32, (lo, hi): (i32, i32), size: usize) -> f32 {
            (((n.clamp(lo, hi) as i64 - lo as i64) * (size - 1) as i64) as f64
                / (hi as i64 - lo as i64) as f64) as f32
        }
        let x = scale(x, self.x, WIDTH);
        let y = scale(y, self.y, HEIGHT);
        if self.rotate {
            Position {
                x: (WIDTH - 1) as f32 - x,
                y: (HEIGHT - 1) as f32 - y,
            }
        } else {
            Position { x, y }
        }
    }
}

/// A finger placed on a dark panel must not become a tap when the power
/// button wakes the panel underneath it.
#[derive(Default)]
pub struct WakePolicy {
    suppress_touch: bool,
}

impl WakePolicy {
    pub fn accept(&mut self, asleep: bool, input: Input) -> bool {
        match input {
            Input::Power | Input::PowerLong => true,
            Input::CancelPointer => {
                self.suppress_touch = false;
                !asleep
            }
            Input::Pointer(p) => {
                if matches!(p, Pointer::Pressed(_)) {
                    self.suppress_touch = asleep;
                }
                let accept = !asleep && !self.suppress_touch;
                if asleep {
                    self.suppress_touch = true;
                }
                if matches!(p, Pointer::Released(_)) {
                    self.suppress_touch = false;
                }
                accept
            }
        }
    }
}

/// Monotonic time since session start, shared by the real and simulated inputs.
#[derive(Default)]
pub struct PowerButton {
    pressed: Option<Duration>,
    long_fired: bool,
}

impl PowerButton {
    pub fn held(&self) -> bool {
        self.pressed.is_some() && !self.long_fired
    }

    pub fn press(&mut self, now: Duration) {
        self.pressed = Some(now);
        self.long_fired = false;
    }

    pub fn release(&mut self, now: Duration) -> Option<Input> {
        let down = self.pressed.take()?;
        (!self.long_fired && now.checked_sub(down)? < Duration::from_millis(900))
            .then_some(Input::Power)
    }

    pub fn poll(&mut self, now: Duration) -> Option<Input> {
        if !self.long_fired && now.checked_sub(self.pressed?)? >= Duration::from_millis(1500) {
            self.long_fired = true;
            return Some(Input::PowerLong);
        }
        None
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }
}

#[cfg(any(test, all(target_os = "linux", feature = "linux")))]
pub(crate) mod touch {
    use super::*;

    #[derive(Clone, Copy, Default)]
    pub(crate) struct Contact {
        pub x: i32,
        pub y: i32,
        pub active: bool,
    }

    pub(crate) struct Contacts {
        calibration: Calibration,
        contacts: [Contact; 16],
        pub slot: usize,
        selected: Option<usize>,
        position: Position,
    }

    impl Contacts {
        pub fn new(calibration: Calibration, x: i32, y: i32) -> Self {
            Self {
                calibration,
                contacts: [Contact {
                    x,
                    y,
                    active: false,
                }; 16],
                slot: 0,
                selected: None,
                position: Position::default(),
            }
        }

        pub fn current(&mut self) -> Option<&mut Contact> {
            self.contacts.get_mut(self.slot)
        }

        pub fn cancel(&mut self) -> Input {
            self.selected = None;
            self.contacts.fill(Contact::default());
            Input::CancelPointer
        }

        pub fn report(&mut self) -> Option<Input> {
            if let Some(slot) = self.selected
                && !self.contacts[slot].active
            {
                self.selected = None;
                // A second finger must wait for its own new tracking ID.
                for c in &mut self.contacts {
                    c.active = false;
                }
                return Some(Input::Pointer(Pointer::Released(self.position)));
            }
            let slot = self
                .selected
                .or_else(|| self.contacts.iter().position(|c| c.active))?;
            let contact = self.contacts[slot];
            let next = self.calibration.map(contact.x, contact.y);
            let action = if self.selected.is_none() {
                Pointer::Pressed(next)
            } else if self.position != next {
                Pointer::Moved(next)
            } else {
                return None;
            };
            self.position = next;
            self.selected = Some(slot);
            Some(Input::Pointer(action))
        }
    }
}
