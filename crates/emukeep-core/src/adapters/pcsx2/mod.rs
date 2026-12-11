//! The PCSX2 adapter: PlayStation 2, as an AppImage, the Flatpak and a native install keep it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, IdRules, Install, OpenFile, ProbeRecipe, RunState, Unsupported,
    read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::codec::{self, Format};
use super::host::Host;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::version::{self, VersionTables};

mod installs;

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct Pcsx2Adapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
}

impl Pcsx2Adapter {
    /// An adapter that reads an AppImage with the AppImage's own runtime.
    pub fn new(name: &str, host: Host) -> Self {
        Self::with_runtime(name, host, Arc::new(RunsImage))
    }

    /// An adapter that reads an AppImage with `runtime`.
    pub fn with_runtime(name: &str, host: Host, runtime: Arc<dyn AppImageRuntime>) -> Self {
        Self {
            name: name.to_owned(),
            host,
            runtime,
        }
    }
}

impl Adapter for Pcsx2Adapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        Some(version::pcsx2())
    }

    fn installs(&self) -> Vec<Install> {
        installs::locations(&self.host)
            .iter()
            .map(|location| location.install(self.runtime.as_ref()))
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
        // A native install goes by its binary's name, the Flatpak by its app id, and an AppImage,
        // whose command name is `AppRun`, by the executable inside it, whatever the AppImage is
        // called.
        [
            run_state(processes, Some(installs::BINARY), None),
            run_state(processes, None, Some(installs::FLATPAK_ID)),
            runs_executable(processes, installs::BINARY),
        ]
        .into_iter()
        .fold(RunState::NotRunning, worse)
    }

    fn probe_recipe(&self) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported { what: "probing" })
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
