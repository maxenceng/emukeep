//! The ES-DE adapter: the frontend, which takes content files only.
//!
//! ES-DE reads its own systems and find rules from `custom_systems/` of its folder, `~/ES-DE`. The
//! intent places files there from its `files/`; ES-DE has no setting emukeep edits, so it has no
//! logical file, and a native entry for it is refused when the intent loads.

use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, InstallKind, OpenFile, ProbeRecipe, RunState,
    Unsupported,
};
use super::content;
use super::host::Host;
use super::process::{ProcessList, run_state, worse};
use super::version::VersionTables;

/// ES-DE's folder in the user's home.
const FOLDER: &str = "ES-DE";
/// Where ES-DE reads the systems and find rules of the user, under its folder.
const CUSTOM_SYSTEMS: &str = "custom_systems";

/// What ES-DE is called in the process list: its executable, and its AppImage.
const PROCESSES: [&str; 3] = ["es-de", "ES-DE", "ES-DE.AppImage"];

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct EsDeAdapter {
    name: String,
    host: Host,
}

impl EsDeAdapter {
    pub fn new(name: &str, host: Host) -> Self {
        Self {
            name: name.to_owned(),
            host,
        }
    }
}

impl Adapter for EsDeAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        None
    }

    fn installs(&self) -> Vec<Install> {
        if !self.host.home.join(FOLDER).is_dir() {
            return Vec::new();
        }
        vec![Install {
            kind: InstallKind::Native,
            version: None,
            files: std::collections::BTreeMap::new(),
            start: None,
        }]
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

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        PROCESSES
            .iter()
            .map(|name| run_state(processes, Some(name), None))
            .fold(RunState::NotRunning, worse)
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported {
            what: "probing a new build",
        })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let relative = content::inside(files, relative)?;
        Ok(self
            .host
            .home
            .join(FOLDER)
            .join(CUSTOM_SYSTEMS)
            .join(relative))
    }
}
