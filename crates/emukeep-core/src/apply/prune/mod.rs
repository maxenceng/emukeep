//! `prune`: removing the per-game overrides that change nothing, and the references to controller
//! profiles that are not there. It is a part of the apply context: it reads each target's
//! per-game files through its adapter, plans what to remove from what the adapter read and what
//! the intent pins, and saves through the adapters' own safe save.
//!
//! A target goes through, in order: its adapter and installs; for a run that writes, whether it
//! runs, refused as `apply` refuses it; the doctor's checks of the target, handed in as an
//! [`Admission`](super::Admission); reading and judging each install's per-game files; and for a
//! run that writes, a copy of every file about to change into a backup folder, then the changes.
//!
//! Decisions someone could reverse without knowing why:
//!
//! - **A dry run is the default and writes nothing**, not even a backup; `--apply` writes. A dry
//!   run still refuses what the checks refuse, but works while the emulator runs, since it only
//!   reads.
//! - **Backups go through a [`Backups`] port** the CLI implements with `update`'s store, so this
//!   context names no `update` type. One call covers every file of a target: if it fails, none of
//!   that target's files is changed.
//! - **A file is judged from what its adapter read, not from the intent's run**: prune looks at
//!   what the emulator reads today. A key the intent sets is pinned and never listed.
//! - **A file whose every key is removed is deleted**, unless its adapter says the emulator would
//!   then read another file (Cemu's shipped profile), in which case it stays and says why.

mod judge;
mod outcome;
mod pins;
mod render;
mod run;
mod save;

use std::path::{Path, PathBuf};

use super::{Adapters, Admission};
use crate::adapters::ProcessList;
use crate::intent::TargetCatalog;

pub use outcome::{FileOutcome, Missing, Redundant, Report, TargetOutcome, Whole};
pub use render::{json, text};
pub use run::run;

/// What `prune` was asked.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The targets named on the command line; none means every target of the intent.
    pub targets: &'a [String],
    /// Change the files, after copying each to the backups. Without it, nothing is written.
    pub apply: bool,
    pub force: bool,
}

/// Where a prune keeps the copy of each file it is about to change.
pub trait Backups {
    /// Copies `files` of `target`, keeping each one's path, into this run's backup folder.
    /// An error says why one could not be, and means none of them is to be changed.
    fn keep(&self, target: &str, files: &[PathBuf]) -> Result<(), String>;

    /// The folder this run's copies go into, which the report prints.
    fn folder(&self) -> &Path;
}

/// What `prune` reads of the machine.
pub struct Machine<'a> {
    pub adapters: &'a dyn Adapters,
    pub processes: &'a dyn ProcessList,
    pub gate: &'a dyn Fn(&str) -> Admission,
    /// What the adapters know of the keys a layout or a profile writes, so those are pinned.
    pub catalog: &'a dyn TargetCatalog,
    pub backups: &'a dyn Backups,
}
