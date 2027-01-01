use std::path::PathBuf;

use crate::apply::Status;
use crate::intent::{NativeKey, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Redundant {
    pub key: NativeKey,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub key: NativeKey,
    pub profile: String,
    pub looked_in: PathBuf,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whole {
    Same { as_file: PathBuf },
    Kept(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileOutcome {
    pub path: PathBuf,
    pub game: String,
    pub redundant: Vec<Redundant>,
    pub missing: Vec<Missing>,
    pub whole: Option<Whole>,
    pub deleted: bool,
    pub kept: Option<String>,
}

impl FileOutcome {
    pub fn changes(&self) -> bool {
        self.deleted || self.redundant.len() + self.removable() > 0
    }

    pub fn removable(&self) -> usize {
        self.missing.iter().filter(|m| !m.pinned).count()
    }

    pub fn is_news(&self) -> bool {
        self.changes()
            || !self.missing.is_empty()
            || matches!(&self.whole, Some(Whole::Kept(_)))
            || self.kept.is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetOutcome {
    pub target: String,
    pub status: Status,
    pub reason: Option<String>,
    pub warnings: Vec<String>,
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

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub apply: bool,
    pub backups: Option<PathBuf>,
    pub targets: Vec<TargetOutcome>,
}

impl Report {
    pub fn succeeded(&self) -> bool {
        self.targets
            .iter()
            .all(|t| !matches!(t.status, Status::Refused | Status::Failed))
    }
}
