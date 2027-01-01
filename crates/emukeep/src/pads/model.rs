use std::collections::BTreeMap;
use std::path::PathBuf;

use emukeep_core::adapters::StoredBinding;
use emukeep_core::controllers::Verdict;

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub targets: &'a [String],
    pub fix: bool,
    pub yes: bool,
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoMapView {
    Known(BTreeMap<String, AutoMapState>),
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMapState {
    pub on: bool,
    pub setting: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub library: String,
    pub host_copy: bool,
    pub own_failed: Vec<String>,
    pub sdl2: bool,
    pub hints: Vec<(String, String)>,
    pub env: Vec<(String, String)>,
    pub pads: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    NotAsked,
    NeedsYes,
    Done,
    Refused(String),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Line {
    pub binding: StoredBinding,
    pub verdict: Option<Verdict>,
    pub target: Option<Target>,
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: String,
    pub pads: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct InstallReport {
    pub label: String,
    pub listing: Option<Listing>,
    pub not_listed: Option<String>,
    pub lines: Vec<Line>,
    pub unreadable: Vec<(PathBuf, String)>,
}

#[derive(Debug, Clone)]
pub enum TargetState {
    NotChecked(String),
    Skipped(String),
    Refused(String),
    Installs(Vec<InstallReport>),
}

#[derive(Debug, Clone)]
pub struct TargetReport {
    pub name: String,
    pub state: TargetState,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub targets: Vec<TargetReport>,
}

impl Report {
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
