//! What a run of `update` asks of the rest of emukeep, as seams: the CLI answers each from the
//! context that owns it (the adapters, the doctor's checks, the candidate's fetch, the probe and
//! `apply`), so the order of the steps and what a failure does are decided here and tested with
//! fakes.

use std::path::PathBuf;

use crate::adapters::Installation;
use crate::update::candidate::{Candidate, Obtained};
use crate::update::report::Report;

/// How an install's build is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Promotable {
    /// A program build: an AppImage at `path`, which the candidate is renamed onto.
    Program { path: PathBuf },
    /// A Flatpak from Flathub: `app_ref` in `installation`, deployed now as `installed_commit`,
    /// which is what a failed promotion deploys again. The candidate's commit is the one promoted.
    Flatpak {
        installation: Installation,
        app_ref: String,
        installed_commit: String,
    },
}

/// The install of an emulator that `update` follows: the one `launch` starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    pub promotable: Promotable,
    /// Its version, as the adapter's scheme writes it; `None` when it cannot be read.
    pub version: Option<String>,
    /// Every file `apply` may write for it: its logical files, the per-game files the intent
    /// names, and what the CLI adds from `apply`'s own plan (content files). They are backed up
    /// before a promotion.
    pub files: Vec<PathBuf>,
    /// Every folder `apply` places whole for it (a graphic pack, a mod), from `apply`'s plan.
    pub folders: Vec<PathBuf>,
}

/// The candidate's version against the installed one's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Age {
    /// Older than the installed build: its version.
    Older(String),
    /// Not older, or not comparable: its version when it can be read.
    Newer(Option<String>),
}

/// The steps of a run that belong to other contexts.
pub trait UpdateSteps {
    /// Every target of the intent, which a run with no emulator named goes through.
    fn every_target(&self) -> Vec<String>;

    /// Why the run is postponed, when a frontend that starts emulators runs (ES-DE).
    fn frontend_running(&self) -> Option<String>;

    /// Why `emulator` is skipped, when it runs or whether it runs cannot be told.
    fn running(&self, emulator: &str) -> Option<String>;

    /// The install `update` follows, or why emukeep does not update `emulator`.
    fn followed(&self, emulator: &str) -> Result<Followed, String>;

    /// Whether the checks `update` needs for `emulator` pass: the reason when one is missing.
    fn admitted(&self, emulator: &str) -> Result<(), String>;

    /// The candidate of its channel, fetched and verified; the report `check-update` would give
    /// when there is none.
    fn obtain(&self, emulator: &str) -> Result<Obtained, Box<Report>>;

    /// The candidate's version against the installed build's.
    fn candidate_version(&self, emulator: &str, candidate: &Candidate) -> Age;

    /// `check-update` on the candidate.
    fn probe(&self, emulator: &str, candidate: &Candidate) -> Report;

    /// `apply` of `emulator` alone: what it wrote, or why it failed.
    fn apply(&self, emulator: &str) -> Result<Vec<String>, String>;
}

/// How much a notification asks for attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Normal,
    Critical,
}

/// Desktop notifications. One that cannot be shown is not an error of the run.
pub trait Notify {
    fn notify(&self, urgency: Urgency, title: &str, body: &str);
}
