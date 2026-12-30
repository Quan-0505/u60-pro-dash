#![forbid(unsafe_code)]

//! Deterministic small-screen behavior. No device, UI loop, storage or network access.

pub mod compositor;
pub mod gesture;
pub mod navigation;
pub mod overlay;
pub mod registry;
pub mod theme;
