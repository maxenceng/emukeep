//! The controllers context: which physical pads are connected, as SDL3 sees them.

mod binding;
mod cache;
mod connected;
mod devices;
mod family;
mod guid;
mod layouts;
mod physical;
mod resolve;
mod roster;
mod routed;
mod sandbox;
mod sdl3;
mod setup;
mod wire;

pub use binding::{Named, Stored, Unknown, Verdict, judge};
pub use cache::{Cache, CacheKey, cache_dir};
pub use connected::{ConnectedPad, PadDetails, PadType};
pub use devices::fingerprint as input_devices;
pub use family::Family;
pub use guid::{BUS_BLUETOOTH, BUS_USB};
pub use guid::{GuidError, SdlGuid};
pub use layouts::{
    Order, Players, Wanted, default_controls, default_hotkeys, forced_order, hotkeys, order, plan,
    resolve, under_steam,
};
pub use physical::{Hardware, PhysicalPad, Unidentifiable};
pub use resolve::{Enumeration, Refused, Resolver, Tried, Used, system_libraries};
pub use roster::Roster;
pub use routed::Routed;
pub use sandbox::{FlatpakEnumerator, MODE as SANDBOX_MODE, Output, Runner, SystemRunner, serve};
pub use sdl3::Sdl3;
pub use setup::{EnumerateError, Library, PadEnumerator, Setup};
