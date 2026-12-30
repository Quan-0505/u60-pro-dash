use super::{clock, directory, read, RUN};
pub use core_protocol::review::*;

pub const FILE:&str="/tmp/u60-m2/m7.json";
pub const LIMIT:u64=12288;

pub fn read_frame() -> Option<Report> {
    if !directory(RUN, 61060, 0o710) {
        return None;
    }
    let frame: Report = serde_json::from_slice(&read(FILE, 61060, 0o640, LIMIT)?).ok()?;
    let (at, tick) = clock()?;
    frame.current(at, tick).then_some(frame)
}
