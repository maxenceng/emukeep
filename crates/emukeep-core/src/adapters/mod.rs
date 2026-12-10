//! The adapters context: what is known about each target's own files.
//!
//! An [`Adapter`] finds a target's installs, opens each logical file with its [`codec`], says
//! whether the target runs and declines what it does not know. [`GenericFileAdapter`] handles
//! any target the intent declares with `[paths]`; the [`AdapterRegistry`] hands out the adapter
//! of each target and is the intent loader's catalog. [`stage_entries`] edits a target's files in
//! memory and [`OpenFile::save`] writes one; when to write is `apply`'s call. What is true of a version range lives in the [`version`] tables,
//! compiled in as data.

mod adapter;
pub mod codec;
mod dolphin;
mod generic;
mod host;
mod process;
mod registry;
mod stage;
pub mod version;

pub use adapter::{
    Adapter, AdapterError, IdRules, Install, InstallKind, OpenFile, ProbeRecipe, RunState,
    Unsupported,
};
pub use dolphin::DolphinAdapter;
pub use generic::GenericFileAdapter;
pub use host::Host;
pub use process::{ProcessList, SystemProcesses};
pub use registry::AdapterRegistry;
pub use stage::stage_entries;
