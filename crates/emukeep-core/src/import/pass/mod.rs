//! The import run: under a lock, import passes over the watch folders, each of which settles each
//! item, extracts an archive, hands the files to the system's importer, and sends what was consumed
//! to the Trash and what failed to the failed folder; then a log, one notification and
//! `merge-discs`.
//!
//! An importer is the seam: the pass knows nothing of a Switch or a PS3 file. A system with no
//! importer has its watch folder left completely untouched.

mod archive;
pub(in crate::import) use archive::SCRATCH_PREFIX;
pub(in crate::import) use names::safe_name;
mod clock;
mod extract;
mod failed;
mod importer;
mod item;
mod lock;
mod log;
mod named;
mod names;
mod report;
mod run;
mod settle;

pub use clock::{Clock, SystemClock};
pub use importer::{Found, Importer, Importers};
pub use lock::Lock;
pub use report::{Failure, Report, text};
pub use run::run;
pub use settle::{SETTLE, WRITING};

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::trash::Trash;
use crate::notify::Notify;

/// How long a run waits, and for what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// A run that is still waiting for downloads after this long stops, and the next run goes on.
    pub run: Duration,
    /// How long a run waits between two passes while a download is still being written.
    pub between_passes: Duration,
    /// How long one extraction may take before `7z` is stopped and the archive fails.
    pub extraction: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            run: Duration::from_secs(6 * 3600),
            between_passes: Duration::from_secs(15),
            extraction: Duration::from_secs(2 * 3600),
        }
    }
}

/// `merge-discs`, run once the run is done.
pub struct Merge<'a> {
    pub machine: &'a super::Machine<'a>,
    pub request: &'a super::Request<'a>,
}

/// What a run reads and does on the machine.
pub struct Machine<'a> {
    pub importers: &'a Importers,
    pub clock: &'a dyn Clock,
    pub trash: &'a Trash<'a>,
    /// The `7z` program, when one is installed.
    pub extractor: Option<&'a Path>,
    /// The notifier, when `notify-send` is installed.
    pub notify: Option<&'a dyn Notify>,
    /// Asked between steps, and by what waits: a run that is interrupted leaves each item either
    /// fully imported or where it was, and removes its scratch.
    pub interrupted: &'a dyn Fn() -> bool,
    /// Run once the run is done, when given.
    pub merge: Option<Merge<'a>>,
    pub limits: Limits,
}

/// Where a run keeps what is its own.
pub struct Paths<'a> {
    /// The user's home: `~` in a watch folder, and the failed folder under `Downloads`.
    pub home: &'a Path,
    /// The lock file, under the state folder.
    pub lock: &'a Path,
    /// `import.log`, under the state folder.
    pub log: &'a Path,
}

/// What a run works on.
pub enum Selection<'a> {
    /// Every item of every watch folder, as the timer and the path unit start it.
    Watching,
    /// These paths now, without waiting for them to settle. The system is the watch folder each
    /// is in, or `system`.
    Items {
        paths: &'a [PathBuf],
        system: Option<&'a str>,
    },
}

/// What `import` was asked.
pub struct Request<'a> {
    pub paths: Paths<'a>,
    pub selection: Selection<'a>,
}
