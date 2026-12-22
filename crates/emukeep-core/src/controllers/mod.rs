//! The controllers context: which physical pads are connected, as SDL3 sees them.

mod connected;
mod guid;
mod physical;
mod roster;

pub use connected::{ConnectedPad, PadType};
pub use guid::{GuidError, SdlGuid};
pub use physical::{Hardware, PhysicalPad, Unidentifiable};
pub use roster::Roster;
