//! What an apply run reports: one outcome per target, and the changes it made or would make.

use std::path::PathBuf;

/// How one target of an apply run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Its files were changed, or with `--dry-run` would be.
    Written,
    /// Its files already hold the intent, and are left byte-identical.
    Unchanged,
    /// It has no install on this machine and was not named on the command line.
    Skipped,
    /// It was not touched, for the reason given: it runs, its checks fail, what the intent asks
    /// of it is refused, or a file could not be read before the first write. Only a first run may
    /// have changed something by then: the config it made stays and is among the changes.
    Refused,
    /// A save, the read-back or a placement failed after something was written; what was written
    /// is put back where it could be, and the reason names any file that could not be. Folders
    /// a save created stay.
    Failed,
}

/// One change to a file of a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A config file whose bytes change, with the keys whose values change.
    Keys { path: PathBuf, keys: Vec<String> },
    /// A config the target creates by being started once.
    FirstRun { path: PathBuf },
    /// A content file placed, or a settings file that gains content.
    Placed { path: PathBuf },
    /// A file the layouts and hotkeys write.
    Layout { path: PathBuf },
    /// A player whose pad is gone, unplugged from `system`'s controller, in game `game`'s own
    /// files when there is one.
    Unplugged {
        /// From 1.
        player: usize,
        system: String,
        game: Option<String>,
    },
    /// A code, patch or mod turned on for a game.
    Enabled { game: String, name: String },
    /// Something no game owns, such as a Cemu graphic pack, turned on.
    EnabledGlobally { name: String },
}

/// One target and how its apply ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetOutcome {
    pub target: String,
    pub status: Status,
    /// Why it was skipped, refused or failed; `None` otherwise.
    pub reason: Option<String>,
    /// What was found and the run went on: a check's warning.
    pub warnings: Vec<String>,
    /// What changed, or with `--dry-run` would.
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

/// The display profile an apply run wrote, and why it matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedProfile {
    pub profile: String,
    pub why: String,
}

/// An apply run: every target asked for, in order, with its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Whether nothing was written: the changes are those that would be made.
    pub dry_run: bool,
    /// The display profile written; `None` when the run was given none.
    pub display: Option<MatchedProfile>,
    pub targets: Vec<TargetOutcome>,
}

impl Report {
    /// Whether no target was refused or failed. A skipped target does not count against it.
    pub fn succeeded(&self) -> bool {
        self.targets
            .iter()
            .all(|t| !matches!(t.status, Status::Refused | Status::Failed))
    }
}
