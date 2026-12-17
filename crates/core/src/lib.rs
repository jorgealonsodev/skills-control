//! Skills Control core: harness detection, skill listing and grouping,
//! enabling/disabling with undo, returned-skill tracking and snapshots.
//! No UI code lives here.

pub mod adapters;
pub mod engine;
pub mod env;
pub mod error;
pub mod fsutil;
pub mod groups;
pub mod harness;
pub mod jsonedit;
pub mod registry;
pub mod skill;
pub mod snapshot;

// In-crate tests that use the fault seam of `fsutil` reuse the integration
// tests' fake home, which names the crate.
#[cfg(test)]
extern crate self as skills_control_core;
#[cfg(test)]
mod fault_tests;

pub use env::Env;
pub use error::{Error, Result};
pub use engine::Engine;
