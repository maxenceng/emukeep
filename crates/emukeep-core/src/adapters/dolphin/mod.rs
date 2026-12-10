//! The Dolphin adapter: GameCube and Wii, as the Flatpak and a native install keep them.

use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, OpenFile, ProbeRecipe, RunState, Unsupported,
    read_file,
};
use super::codec::{self, Format};
use super::host::Host;
use super::process::{ProcessList, run_state};
use super::version::{self, VersionTables};

/// What the Qt and no-GUI builds are called in the process list.
const PROCESSES: [&str; 2] = ["dolphin-emu", "dolphin-emu-nogui"];

/// The state that says more: running over not known over not running.
fn worse(a: RunState, b: RunState) -> RunState {
    let rank = |s| match s {
        RunState::Running => 2,
        RunState::CannotList => 1,
        _ => 0,
    };
    if rank(b) > rank(a) { b } else { a }
}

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

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let path = install
            .files
            .get(file)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: file.to_owned(),
            })?;
        let original = read_file(&self.name, file, path)?;
        let codec = codec::open(Format::Ini, file, &original)?;
        Ok(OpenFile {
            path: path.clone(),
            original,
            codec,
        })
    }

    fn game_file(&self, _: &Install, _: &str, _: &str) -> Result<PathBuf, Unsupported> {
        Err(Unsupported {
            what: "per-game files",
        })
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // The Qt build, the no-GUI build and the Flatpak app.
        PROCESSES
            .iter()
            .map(|name| run_state(processes, Some(name), None))
            .chain([run_state(processes, None, Some(installs::FLATPAK_ID))])
            .fold(RunState::NotRunning, worse)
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
