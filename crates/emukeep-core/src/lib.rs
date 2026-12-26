//! Library behind the `emukeep` CLI. The domain arrives with the tickets after the project setup.

/// The version of emukeep, taken from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod adapters;
pub mod apply;
mod capped;
pub mod civil;
pub mod controllers;
pub mod display;
pub mod doctor;
pub mod import;
pub mod intent;
mod json;
mod json_read;
pub mod launch;
pub mod layout;
pub mod notify;
pub mod procs;
pub mod systemd;
pub mod update;
pub mod x11;
