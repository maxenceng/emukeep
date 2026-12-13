//! The DuckStation adapter: PlayStation, as an AppImage, the Flatpak and a native install keep it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, IdRules, Install, OpenFile, OtherConfig,
    ProbeRecipe, RunState, StartMode, Unsupported, read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::codec::{self, Format};
use super::content::Resources;
use super::host::Host;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::version::{self, VersionTables};
use crate::intent::{Content, NativeKey, SemanticEntry, Value};

mod binary;
mod cht;
mod content;
mod discs;
mod discsets;
mod game;
mod ini;
mod installs;
mod keys;

/// The logical file of a game's own settings.
const GAME_FILE: &str = "GameSettings.ini";

/// The logical file of the main config.
const CONFIG: &str = "settings.ini";

/// The native keys a semantic entry of DuckStation writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// Why `id` is not a DuckStation game id, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct DuckstationAdapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
    /// What the installs ship, read once: reading it out of an AppImage runs its runtime.
    resources: Resources,
}

impl DuckstationAdapter {
    /// An adapter that reads an AppImage with the AppImage's own runtime.
    pub fn new(name: &str, host: Host) -> Self {
        Self::with_runtime(name, host, Arc::new(RunsImage))
    }

    /// An adapter that reads an AppImage with `runtime`.
    pub fn with_runtime(name: &str, host: Host, runtime: Arc<dyn AppImageRuntime>) -> Self {
        Self {
            name: name.to_owned(),
            host,
            resources: Resources::new(runtime.clone()),
            runtime,
        }
    }

    /// Where `install` is, with DuckStation's own folders. An AppImage is told from another by
    /// its version when their files are the same, which is one data root for all of them.
    fn location(&self, install: &Install) -> Option<installs::Location> {
        let mut same: Vec<_> = installs::locations(&self.host)
            .into_iter()
            .filter(|location| location.kind() == install.kind && location.files() == install.files)
            .collect();
        if same.len() > 1 {
            same.retain(|location| location.install(self.runtime.as_ref()) == *install);
        }
        same.into_iter().next()
    }

    /// The settings file DuckStation reads for `game`, which is its serial.
    fn game_path(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<PathBuf, AdapterError> {
        if file != GAME_FILE {
            return Err(Unsupported {
                what: "a per-game file other than GameSettings.ini",
            }
            .into());
        }
        game::check(game).map_err(|_| Unsupported {
            what: "a game id other than a serial",
        })?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        let folders = location.folders()?;
        discs::settings_file(&self.name, game, &folders.game_settings, &|| {
            self.resources
                .bytes(&location.resource(installs::Shipped::DiscSets))
        })
    }
}

impl Adapter for DuckstationAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        Some(version::duckstation())
    }

    fn installs(&self) -> Vec<Install> {
        installs::locations(&self.host)
            .iter()
            .map(|location| location.install(self.runtime.as_ref()))
            .collect()
    }

    fn other_config(&self, install: &Install) -> Option<OtherConfig> {
        let location = self.location(install)?;
        let other = location.other_config().filter(|path| path.is_file())?;
        Some(OtherConfig {
            written: location.config(),
            other,
        })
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

    fn open_game(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<OpenFile, AdapterError> {
        let path = self.game_path(install, game, file)?;
        let original = match read_file(&self.name, file, &path) {
            Ok(text) => text,
            Err(AdapterError::NotFound { .. }) => String::new(),
            Err(err) => return Err(err),
        };
        let codec = codec::open(Format::Ini, file, &original)?;
        Ok(OpenFile {
            path,
            original,
            codec,
        })
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        self.game_path(install, game, file)
            .map_err(|err| match err {
                AdapterError::Unsupported(unsupported) => unsupported,
                AdapterError::LaterDisc { .. } => Unsupported {
                    what: "the settings of a later disc, which DuckStation reads from the first disc's file",
                },
                AdapterError::DiscSetsUnreadable { .. } => Unsupported {
                    what: "per-game files while the disc sets cannot be read",
                },
                _ => Unsupported {
                    what: "per-game files while settings.ini, which says where they are, cannot be read",
                },
            })
    }

    fn stage_content(
        &self,
        install: &Install,
        game: &str,
        files: &mut GameFiles,
        source: &Path,
        content: &Content,
    ) -> Result<(), AdapterError> {
        game::check(game).map_err(|_| Unsupported {
            what: "a game id other than a serial",
        })?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game content of an install that is gone",
        })?;
        let game = content::Game {
            target: &self.name,
            id: game,
            folders: location.folders()?,
            config: fs::read_to_string(location.config()).unwrap_or_default(),
            zip: &|shipped| self.resources.zip(&location.resource(shipped)),
            discsets: &|| {
                self.resources
                    .bytes(&location.resource(installs::Shipped::DiscSets))
            },
        };
        content::stage(&game, files, source, content)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // A native install goes by its binary's name, the Flatpak by its app id, and an AppImage,
        // whose command name is `AppRun`, by the executable inside it, whatever the AppImage is
        // called.
        [
            run_state(processes, Some(installs::BINARY), None),
            run_state(processes, None, Some(installs::APP_ID)),
            runs_executable(processes, installs::BINARY),
        ]
        .into_iter()
        .fold(RunState::NotRunning, worse)
    }

    fn probe_recipe(&self) -> Result<ProbeRecipe, Unsupported> {
        // Observed on the 0.1-13119 AppImage, on a scratch config and home under a headless
        // gamescope: SIGTERM to `duckstation-qt` ended it in about 0.1 s, and the main window's
        // geometry was saved on exit only with `NoDesktopFile` set, which keeps it from asking
        // whether to create a launcher shortcut. The wizard waits for an answer while
        // `SetupWizardIncomplete` is true, and `CheckAtStartup` keeps the updater from asking.
        let seed = |section, key, value| (NativeKey::new(CONFIG, Some(section), key), value);
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            vec![
                seed("Main", "SetupWizardIncomplete", Value::Boolean(false)),
                seed("Main", "NoDesktopFile", Value::Boolean(true)),
                seed("AutoUpdater", "CheckAtStartup", Value::Boolean(false)),
            ],
        ))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
    }

    fn place_content(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        Err(Unsupported {
            what: "a .cht without a game",
        }
        .into())
    }
}
