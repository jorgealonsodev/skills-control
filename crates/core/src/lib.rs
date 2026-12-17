//! Skills Control core: harness detection, skill listing and grouping,
//! enabling/disabling with undo, returned-skill tracking and snapshots.
//! No UI code lives here.

pub mod env;
pub mod error;
pub mod fsutil;
pub mod jsonedit;
pub mod skill;

pub use env::Env;
pub use error::{Error, Result};
