//! Standalone passive observer. No routing, rule, tun, or service control plane.
mod assess;
mod collect;
use core_protocol::{history, observer as model};
mod store;
fn main() {
    if store::run().is_err() {
        eprintln!("u60-insight: check state and file integrity");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod scenarios;
