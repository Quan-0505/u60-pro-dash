#![forbid(unsafe_code)]

mod display;
mod input;
mod mock;

pub use display::{Display, HEIGHT, Rect, Surface, WIDTH};
pub use input::{Calibration, Input, InputSource, Pointer, Position, PowerButton, WakePolicy};
pub use mock::MockHal;

pub trait Backlight {
    fn set(&mut self, percent: i32) -> anyhow::Result<()>;
}

#[cfg(all(target_os = "linux", feature = "linux"))]
pub mod linux;

#[cfg(test)]
mod tests;
