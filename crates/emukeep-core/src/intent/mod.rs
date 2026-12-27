//! The intent context: finding the intent dir and loading it into an [`Intent`].
//!
//! The loader reads `emukeep.toml`, `emulators/*.toml` and `files/`, and either returns the whole
//! intent or every problem found, each with its file and line. Nothing is written either way.

mod catalog;
mod load;
mod locate;
mod model;
mod problem;

pub use catalog::{AdapterKind, SemanticEntry, TargetCatalog};
pub use load::load;
pub use locate::{IntentDir, IntentDirSource, LocateError, locate};
pub use model::{
    Aspect, Content, ContentRef, DEFAULT_PROFILE, Device, DiscGroup, DisplayProfile, Element,
    Enabling, FileFormat, FirstRunStart, GameLaunchEntries, GenericFile, GpuClass, Hotkey,
    HotkeyEntry, IMPORT_SYSTEMS, Intent, LaunchEntries, Layout, Motion, NativeEntry, NativeKey,
    Nintendo, ProcessSpec, ProfileMatch, RenderTarget, Scope, Setting, Target, TargetKind,
    UpdateChannel, Value, WatchFolder, import_systems_text,
};
pub use problem::{Place, Problem};
