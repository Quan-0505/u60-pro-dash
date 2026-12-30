//! Wire models and pure transformations. Files, clocks and permissions belong to callers.
#![forbid(unsafe_code)]

pub mod history;
pub mod observer;
pub mod policy;
pub mod projection;
pub mod review;
pub mod telemetry;

#[cfg(test)]
mod tests;
