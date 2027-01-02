use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Written,
    Unchanged,
    Skipped,
    Refused,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Keys {
        path: PathBuf,
        keys: Vec<String>,
    },
    FirstRun {
        path: PathBuf,
    },
    Placed {
        path: PathBuf,
    },
    Layout {
        path: PathBuf,
    },
    Unplugged {
        player: usize,
        system: String,
        game: Option<String>,
    },
    LayoutRemoved {
        player: usize,
        system: String,
        game: String,
    },
    Enabled {
        game: String,
        name: String,
    },
    EnabledGlobally {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetOutcome {
    pub target: String,
    pub status: Status,
    pub reason: Option<String>,
    pub warnings: Vec<String>,
    pub changes: Vec<Change>,
}

impl TargetOutcome {
    pub(super) fn new(target: &str, status: Status) -> Self {
        Self {
            target: target.to_owned(),
            status,
            reason: None,
            warnings: Vec::new(),
            changes: Vec::new(),
        }
    }

    pub(super) fn warning(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    pub(super) fn changing(mut self, changes: Vec<Change>) -> Self {
        self.changes = changes;
        self
    }

    pub(super) fn because(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedProfile {
    pub profile: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub dry_run: bool,
    pub display: Option<MatchedProfile>,
    pub targets: Vec<TargetOutcome>,
}

impl Report {
    pub fn succeeded(&self) -> bool {
        self.targets
            .iter()
            .all(|t| !matches!(t.status, Status::Refused | Status::Failed))
    }
}
