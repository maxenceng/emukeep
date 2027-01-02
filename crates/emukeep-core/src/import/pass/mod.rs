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
mod recover;
mod report;
mod run;
mod settle;

pub use clock::{Clock, SystemClock};
pub use importer::{Found, Importer, Importers, Recovered, Recovery};
pub use lock::Lock;
pub use report::{Failure, Report, text};
pub use run::run;
pub use settle::{SETTLE, WRITING};

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::trash::Trash;
use crate::notify::Notify;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub run: Duration,
    pub between_passes: Duration,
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

pub struct Merge<'a> {
    pub machine: &'a super::Machine<'a>,
    pub request: &'a super::Request<'a>,
}

pub struct Machine<'a> {
    pub importers: &'a Importers,
    pub clock: &'a dyn Clock,
    pub trash: &'a Trash<'a>,
    pub extractor: Option<&'a Path>,
    pub notify: Option<&'a dyn Notify>,
    pub interrupted: &'a dyn Fn() -> bool,
    pub merge: Option<Merge<'a>>,
    pub limits: Limits,
}

pub struct Paths<'a> {
    pub home: &'a Path,
    pub lock: &'a Path,
    pub log: &'a Path,
}

pub enum Selection<'a> {
    Watching,
    Items {
        paths: &'a [PathBuf],
        system: Option<&'a str>,
    },
}

pub struct Request<'a> {
    pub paths: Paths<'a>,
    pub selection: Selection<'a>,
}
