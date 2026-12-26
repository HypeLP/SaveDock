//! Everything SaveDock does without a user interface: finding games and saves,
//! versioned backups, restore with undo, and import of older backups.

pub mod catalog;
pub mod error;
pub mod files;
pub mod folders;
pub mod import;
pub mod launchers;
pub mod registry;
mod restore;
pub mod scan;
pub mod store;

pub use error::{Error, Result};
