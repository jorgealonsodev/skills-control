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

pub use env::Env;
pub use error::{Error, Result};
pub use engine::Engine;
