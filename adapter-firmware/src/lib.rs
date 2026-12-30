#![forbid(unsafe_code)]

//! Pure adapters. Acquisition, authentication and write execution remain with
//! the caller. A profile is selected explicitly, never guessed from a reply.

mod capability;
mod mock;
mod mwrt;
mod stock;

pub use capability::{
    Access, Capability, CapabilitySet, Decision, MANIFEST_VERSION, PAGES, Profile, Reading, Reason,
};
use core_protocol::telemetry::Snapshot;
pub use mock::Mock;
pub use mwrt::{Mwrt739, SampleError};
pub use stock::{STC_KEYS, Stock515, UPNP_KEYS, VPN_KEYS, charge_mode, switch};

pub trait DeviceAdapter {
    const CAPABILITIES: CapabilitySet;
    fn snapshot(&self) -> Snapshot;
}

#[cfg(test)]
mod tests;
