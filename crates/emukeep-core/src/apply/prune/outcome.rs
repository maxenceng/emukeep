//! What a prune run reports: one outcome per target, and for each, what it found in each
//! per-game file.

use std::path::PathBuf;

use crate::apply::Status;
use crate::intent::{NativeKey, Value};

/// A key of a game's file whose removal changes nothing the emulator reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Redundant {
    pub key: NativeKey,
    pub value: Value,
}

/// A key naming a controller profile that is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub key: NativeKey,
    pub profile: String,
    pub looked_in: PathBuf,
    /// The intent sets the key, so it is reported and kept.
    pub pinned: bool,
}

/// What becomes of a file the emulator reads whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whole {
    /// It holds what the file below it holds: it is deleted.
    Same { as_file: PathBuf },
    /// It is left as it is, for the reason given.
    Kept(String),
}

/// What was found in one per-game file.
#[derive(Debug, Clone, PartialEq)]
pub struct FileOutcome {
    pub path: PathBuf,
    pub game: String,
    pub redundant: Vec<Redundant>,
    pub missing: Vec<Missing>,
    /// Set for a file judged whole.
    pub whole: Option<Whole>,
    /// Whether the file is deleted: nothing is left in it, or it is a copy of the file below.
    pub deleted: bool,
    /// Why a file with nothing left stays, when it does.
    pub kept: Option<String>,
}

impl FileOutcome {
    /// Whether the file changes, or with a dry run would.
    pub fn changes(&self) -> bool {
        self.deleted || self.redundant.len() + self.removable() > 0
    }

    /// The missing references prune removes: those the intent does not set.
    pub fn removable(&self) -> usize {
        self.missing.iter().filter(|m| !m.pinned).count()
    }

    /// Whether there is anything to say about the file.
    pub fn is_news(&self) -> bool {
        self.changes()
            || !self.missing.is_empty()
            || matches!(&self.whole, Some(Whole::Kept(_)))
            || self.kept.is_some()
    }
}

/// One target and how its prune ended.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetOutcome {
    pub target: String,
    pub status: Status,
    pub reason: Option<String>,
    pub warnings: Vec<String>,
    /// The files with something to report.
    pub files: Vec<FileOutcome>,
}

impl TargetOutcome {
    pub(super) fn new(target: &str, status: Status) -> Self {
        Self {
            target: target.to_owned(),
            status,
            reason: None,
            warnings: Vec::new(),
            files: Vec::new(),
        }
    }

    pub(super) fn warned(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    pub(super) fn because(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

/// A prune run: every target asked for, in order, with its outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Whether files were changed: false is a dry run, which lists what would be.
    pub apply: bool,
    /// The folder the files changed were copied to first, when any were.
    pub backups: Option<PathBuf>,
    pub targets: Vec<TargetOutcome>,
}

impl Report {
    /// Whether no target was refused or failed. Finding something to prune is no failure.
    pub fn succeeded(&self) -> bool {
        self.targets
            .iter()
            .all(|t| !matches!(t.status, Status::Refused | Status::Failed))
    }
}
