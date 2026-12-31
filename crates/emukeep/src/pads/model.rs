//! What `pads` finds and does, as values the renderer and the exit code read.

use std::collections::BTreeMap;
use std::path::PathBuf;

use emukeep_core::adapters::StoredBinding;
use emukeep_core::controllers::Verdict;

/// What `pads` was asked.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The targets named on the command line; none means every emulator of the intent.
    pub targets: &'a [String],
    /// Rewrite the drifted bindings.
    pub fix: bool,
    /// With `fix`, also point each stale binding of an active config at the pad of its family in
    /// its player slot.
    pub yes: bool,
    /// Write a target even when the running processes cannot be listed.
    pub force: bool,
}

/// Whether EmuDeck's AutoMap rewrites an emulator's pad bindings at each launch, as the CLI read
/// it from the EmuDeck adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoMapView {
    /// The state of each emulator it rewrites, by the name the intent gives it; an emulator it
    /// does not rewrite is not in it. Empty when EmuDeck is not installed.
    Known(BTreeMap<String, AutoMapState>),
    /// EmuDeck is installed and its files could not be read: why.
    Unreadable(String),
}

/// AutoMap for one emulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMapState {
    pub on: bool,
    /// The setting that turns it off, as a person finds it in EmuDeck's settings, with the file.
    pub setting: String,
}

/// How the pads were listed, as the output says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The libSDL3 that listed them, with where it ran.
    pub library: String,
    /// Whether the host's libSDL3 listed them and not the emulator's own.
    pub host_copy: bool,
    /// What was tried first, and why it failed, when the host's copy was used.
    pub own_failed: Vec<String>,
    /// Whether the emulator reads input through SDL2, which the pads were not listed with.
    pub sdl2: bool,
    pub hints: Vec<(String, String)>,
    pub env: Vec<(String, String)>,
    pub pads: Vec<String>,
}

/// What happened to a binding `--fix` was asked to rewrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Not asked to: the run reports only.
    NotAsked,
    /// Stale, and `--yes` was not given: this is where it would be pointed.
    NeedsYes,
    /// Rewritten to this id.
    Done,
    /// Not rewritten, for this reason.
    Refused(String),
    /// Written and put back, for this reason.
    Failed(String),
}

/// One binding, and what was found of it.
#[derive(Debug, Clone)]
pub struct Line {
    pub binding: StoredBinding,
    /// `None` when the binding could not be judged because no pad was listed.
    pub verdict: Option<Verdict>,
    /// The id the binding is to be rewritten to and the pads it names, for a drifted binding and
    /// a stale one that has a pad to point at.
    pub target: Option<Target>,
    pub change: Change,
}

/// What a binding is rewritten to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: String,
    /// The names of the connected pads it names.
    pub pads: Vec<String>,
}

/// One install of a target.
#[derive(Debug, Clone)]
pub struct InstallReport {
    pub label: String,
    pub listing: Option<Listing>,
    /// Why the pads could not be listed, so the bindings were not judged.
    pub not_listed: Option<String>,
    pub lines: Vec<Line>,
    /// The files of bindings that could not be read, with why.
    pub unreadable: Vec<(PathBuf, String)>,
}

/// What became of one target.
#[derive(Debug, Clone)]
pub enum TargetState {
    /// No binding of it is checked, for this reason.
    NotChecked(String),
    /// It was left alone, for this reason: no install, or a check of its feature is missing.
    Skipped(String),
    /// It was refused, as the user asked for it and it cannot be done.
    Refused(String),
    Installs(Vec<InstallReport>),
}

/// One target of the run.
#[derive(Debug, Clone)]
pub struct TargetReport {
    pub name: String,
    pub state: TargetState,
    /// What the run goes on despite, and what was refused for the whole target.
    pub notes: Vec<String>,
}

/// What `pads` found.
#[derive(Debug, Clone)]
pub struct Report {
    pub targets: Vec<TargetReport>,
}

impl Report {
    /// Whether the run succeeded: no stale binding of a plugged in player of an active config
    /// remains, no fix was
    /// refused or failed, and every file could be read and every pad listed. A drifted binding
    /// left by a run that did not ask to fix it is not a failure, nor is a stale binding of a
    /// saved profile, which may be kept for a pad not connected now.
    pub fn succeeded(&self) -> bool {
        self.targets.iter().all(|target| match &target.state {
            TargetState::Refused(_) => false,
            TargetState::NotChecked(_) | TargetState::Skipped(_) => true,
            TargetState::Installs(installs) => installs.iter().all(|install| {
                install.not_listed.is_none()
                    && install.unreadable.is_empty()
                    && install.lines.iter().all(|line| line.is_acceptable())
            }),
        })
    }
}

impl Line {
    /// Whether the line leaves nothing wrong behind it.
    fn is_acceptable(&self) -> bool {
        match (&self.verdict, &self.change) {
            (_, Change::Refused(_) | Change::Failed(_)) => false,
            (Some(Verdict::Stale { .. }), _)
                if self.binding.slot.is_none() || self.binding.unplugged =>
            {
                true
            }
            (Some(Verdict::Stale { .. }), change) => *change == Change::Done,
            _ => true,
        }
    }
}
