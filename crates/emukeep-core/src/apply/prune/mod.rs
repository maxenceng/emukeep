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

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub targets: &'a [String],
    pub apply: bool,
    pub force: bool,
}

pub trait Backups {
    fn keep(&self, target: &str, files: &[PathBuf]) -> Result<(), String>;

    fn folder(&self) -> &Path;
}

pub struct Machine<'a> {
    pub adapters: &'a dyn Adapters,
    pub processes: &'a dyn ProcessList,
    pub gate: &'a dyn Fn(&str) -> Admission,
    pub catalog: &'a dyn TargetCatalog,
    pub backups: &'a dyn Backups,
}
