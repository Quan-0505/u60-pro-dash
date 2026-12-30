use crate::{Backlight, Display, HEIGHT, Input, InputSource, PowerButton, Rect, Surface, WIDTH};
use anyhow::{Result, ensure};
use std::time::Duration;

/// A memory panel with deterministic input time. No device discovery or sleeps.
pub struct MockHal {
    pitch: usize,
    frame: Vec<u8>,
    refreshes: Vec<Vec<Rect>>,
    brightness: u8,
    clock: Duration,
    power: PowerButton,
    events: Vec<Input>,
}

impl Default for MockHal {
    fn default() -> Self {
        Self::with_pitch(WIDTH * 2).expect("packed RGB565 panel")
    }
}

impl MockHal {
    pub fn with_pitch(pitch: usize) -> Result<Self> {
        ensure!(
            pitch >= WIDTH * 2 && pitch.is_multiple_of(2) && pitch <= 64 * 1024,
            "invalid simulated pitch"
        );
        Ok(Self {
            pitch,
            frame: vec![0; pitch * HEIGHT],
            refreshes: Vec::new(),
            brightness: 100,
            clock: Duration::ZERO,
            power: PowerButton::default(),
            events: Vec::new(),
        })
    }

    pub fn frame(&self) -> &[u8] {
        &self.frame
    }
    pub fn refreshes(&self) -> &[Vec<Rect>] {
        &self.refreshes
    }
    pub fn brightness(&self) -> u8 {
        self.brightness
    }
    pub fn push(&mut self, event: Input) {
        self.events.push(event);
    }

    pub fn set_power_key(&mut self, down: bool) {
        if down {
            self.power.press(self.clock);
        } else {
            self.events.extend(self.power.release(self.clock));
        }
    }
}

impl Display for MockHal {
    fn with_surface(
        &mut self,
        rotate: bool,
        run: impl FnOnce(&mut Surface<'_>) -> Result<()>,
    ) -> Result<()> {
        let mut dirty = |rects: &[Rect]| {
            self.refreshes.push(rects.to_vec());
            Ok(())
        };
        run(&mut Surface::new(
            &mut self.frame,
            self.pitch,
            rotate,
            &mut dirty,
        )?)
    }
}

impl Backlight for MockHal {
    fn set(&mut self, percent: i32) -> Result<()> {
        self.brightness = percent.clamp(0, 100) as u8;
        Ok(())
    }
}

impl InputSource for MockHal {
    fn power_held(&self) -> bool {
        self.power.held()
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        if self.events.is_empty() {
            self.clock = self.clock.saturating_add(timeout);
        }
        Ok(())
    }

    fn read(&mut self) -> Result<Vec<Input>> {
        self.events.extend(self.power.poll(self.clock));
        Ok(std::mem::take(&mut self.events))
    }
}
