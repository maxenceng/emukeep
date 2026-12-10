//! The Dolphin adapter: GameCube and Wii, as the Flatpak and a native install keep them.

use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, OpenFile, ProbeRecipe, RunState, Unsupported,
};
use super::host::Host;
use super::process::ProcessList;
use super::version::{self, VersionTables};

mod installs;
mod release;

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct DolphinAdapter {
    name: String,
    host: Host,
}

impl DolphinAdapter {
    pub fn new(name: &str, host: Host) -> Self {
        Self {
            name: name.to_owned(),
            host,
        }
    }
}

impl Adapter for DolphinAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        Some(version::dolphin())
    }

    fn installs(&self) -> Vec<Install> {
        installs::detect(&self.host)
            .into_iter()
            .map(|found| found.install)
            .collect()
    }

    fn open(&self, _: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        Err(AdapterError::UnknownFile {
            target: self.name.clone(),
            file: file.to_owned(),
        })
    }

    fn game_file(&self, _: &Install, _: &str, _: &str) -> Result<PathBuf, Unsupported> {
        Err(Unsupported {
            what: "per-game files",
        })
    }

    fn is_running(&self, _: &dyn ProcessList) -> RunState {
        RunState::Undeclared
    }

    fn probe_recipe(&self) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
    }

    fn place_content(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        Err(Unsupported {
            what: "placing content",
        }
        .into())
    }
}
