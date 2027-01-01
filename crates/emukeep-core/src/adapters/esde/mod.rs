use crate::adapters::version::ShippedTable;
use std::path::{Path, PathBuf};

use crate::adapters::adapter::{
    Adapter, AdapterError, IdRules, Install, InstallKind, OpenFile, ProbeRecipe, RunState,
    Unsupported,
};
use crate::adapters::content;
use crate::adapters::host::Host;
use crate::adapters::process::{ProcessList, run_state, worse};

mod emulator;
mod gamelist;
mod library;
mod systems;

pub use emulator::Emulator;
pub use gamelist::{GameEntry, Gamelist};
pub use library::{Active, EsDeLibrary};
pub use systems::{EsCommand, EsSystem};

const FOLDER: &str = "ES-DE";
const CUSTOM_SYSTEMS: &str = "custom_systems";
pub const CUSTOM_SYSTEMS_FILE: &str = "~/ES-DE/custom_systems/es_systems.xml";

const PROCESSES: [&str; 3] = ["es-de", "ES-DE", "ES-DE.AppImage"];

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

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        None
    }

    fn flatpak_app(&self) -> Option<&'static str> {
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

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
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

#[cfg(test)]
mod tests {
    use super::{CUSTOM_SYSTEMS, CUSTOM_SYSTEMS_FILE, FOLDER};

    #[test]
    fn the_custom_systems_file_shown_to_the_user_is_the_one_read() {
        assert_eq!(
            CUSTOM_SYSTEMS_FILE,
            format!("~/{FOLDER}/{CUSTOM_SYSTEMS}/es_systems.xml")
        );
    }
}
