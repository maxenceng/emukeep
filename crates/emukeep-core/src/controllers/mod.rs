//! The controllers context: which physical pads are connected, as SDL3 sees them.

mod cache;
mod connected;
mod devices;
mod guid;
mod physical;
mod resolve;
mod roster;
mod setup;
mod wire;

pub use cache::{Cache, CacheKey, cache_dir};
pub use connected::{ConnectedPad, PadType};
pub use devices::fingerprint as input_devices;
pub use guid::{GuidError, SdlGuid};
pub use physical::{Hardware, PhysicalPad, Unidentifiable};
pub use resolve::{Enumeration, Refused, Resolver, Tried, Used, system_libraries};
pub use roster::Roster;
pub use setup::{EnumerateError, Library, PadEnumerator, Setup};
