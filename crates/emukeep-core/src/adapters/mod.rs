//! The adapters context: what is known about each target's own files.
//!
//! An [`Adapter`] finds a target's installs, opens each logical file with its [`codec`], says
//! whether the target runs and declines what it does not know. [`GenericFileAdapter`] handles
//! any target the intent declares with `[paths]`; the [`AdapterRegistry`] hands out the adapter
//! of each target and is the intent loader's catalog. [`apply_entries`] writes a target's native
//! entries through its adapter. What is true of a version range lives in the [`version`] tables,
//! compiled in as data.

mod adapter;
mod apply;
pub mod codec;
mod generic;
mod process;
mod registry;
pub mod version;

pub use adapter::{
    Adapter, AdapterError, IdRules, Install, InstallKind, OpenFile, ProbeRecipe, RunState,
    Unsupported,
};
pub use apply::{Applied, apply_entries};
pub use generic::GenericFileAdapter;
pub use process::{ProcessList, SystemProcesses};
pub use registry::AdapterRegistry;
