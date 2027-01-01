use std::path::PathBuf;

use crate::adapters::Installation;
use crate::update::candidate::{Candidate, Obtained};
use crate::update::promote::others::HandledFlatpaks;
use crate::update::report::Report;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Promotable {
    Program {
        path: PathBuf,
    },
    Flatpak {
        installation: Installation,
        app_ref: String,
        installed_commit: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    pub promotable: Promotable,
    pub version: Option<String>,
    pub files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Age {
    Older(String),
    Newer(Option<String>),
}

pub trait UpdateSteps {
    fn every_target(&self) -> Vec<String>;

    fn frontend_running(&self) -> Option<String>;

    fn running(&self, emulator: &str) -> Option<String>;

    fn handled_flatpaks(&self) -> HandledFlatpaks;

    fn followed(&self, emulator: &str) -> Result<Followed, String>;

    fn admitted(&self, emulator: &str) -> Result<(), String>;

    fn obtain(&self, emulator: &str) -> Result<Obtained, Box<Report>>;

    fn candidate_version(&self, emulator: &str, candidate: &Candidate) -> Age;

    fn probe(&self, emulator: &str, candidate: &Candidate) -> Report;

    fn apply(&self, emulator: &str) -> Result<Vec<String>, String>;
}
