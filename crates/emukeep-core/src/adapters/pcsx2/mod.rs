//! The PCSX2 adapter: PlayStation 2, as an AppImage, the Flatpak and a native install keep it.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, IdRules, Install, OpenFile, ProbeRecipe,
    RunState, StartMode, Unsupported, read_file,
};
use super::appimage::{self, AppImageRuntime, RunsImage};
use super::codec::{self, Format};
use super::host::Host;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::version::{self, VersionTables};
use super::zip::Zip;
use crate::intent::{Content, NativeKey, SemanticEntry, Value};

mod content;
mod game;
mod installs;
mod keys;
mod pnach;

/// The logical file of a game's own settings.
const GAME_FILE: &str = "GameSettings.ini";

/// The logical file of the main config.
const CONFIG: &str = installs::CONFIG;

/// The native keys a semantic entry of PCSX2 writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// Why `id` is not a PCSX2 game id, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct Pcsx2Adapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
    /// The patches PCSX2 ships, by where they were read from: reading them out of an AppImage
    /// runs its runtime, so each is read once.
    shipped: Arc<Mutex<BTreeMap<PathBuf, content::Shipped>>>,
}

impl Pcsx2Adapter {
    /// Where `install` is, with PCSX2's own folders. An AppImage is told from another by its
    /// version when their files are the same, which is one data root for all of them.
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
            shipped: Arc::default(),
        }
    }

    /// The patches `location`'s install ships, or why they cannot be read.
    fn shipped_patches(&self, location: &installs::Location) -> content::Shipped {
        let bundled = location.bundled_patches();
        let key = match &bundled {
            installs::Bundled::File(path) => path.clone(),
            installs::Bundled::InImage { image, .. } => image.clone(),
        };
        // A poisoned lock still holds whole entries: each is inserted once it is read.
        let mut shipped = self.shipped.lock().unwrap_or_else(PoisonError::into_inner);
        shipped
            .entry(key.clone())
            .or_insert_with(|| {
                self.read_shipped(&bundled)
                    .and_then(Zip::open)
                    .map(Arc::new)
                    .map_err(|err| content::Unreadable {
                        path: key,
                        message: err.to_string(),
                    })
            })
            .clone()
    }

    fn read_shipped(&self, bundled: &installs::Bundled) -> io::Result<Vec<u8>> {
        match bundled {
            installs::Bundled::File(path) => fs::read(path),
            installs::Bundled::InImage { image, member } => {
                let extracted = appimage::extract(self.runtime.as_ref(), image, member)?;
                fs::read(extracted.root().join(member))
                    .map_err(|err| io::Error::new(err.kind(), format!("{member}: {err}")))
            }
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

    fn open_game(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<OpenFile, AdapterError> {
        let path = self.game_file(install, game, file)?;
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

    fn stage_content(
        &self,
        _: &Install,
        _: &str,
        _: &mut OpenFile,
        _: &Path,
        _: &Content,
    ) -> Result<(), AdapterError> {
        // A patch is a file of its own, which this form has nowhere to put.
        Err(Unsupported {
            what: "content that is a file beside the game's settings, through stage_content",
        }
        .into())
    }

    fn stage_game_content(
        &self,
        install: &Install,
        game: &str,
        files: &mut GameFiles,
        source: &Path,
        content: &Content,
    ) -> Result<(), AdapterError> {
        game::check(game).map_err(|_| Unsupported {
            what: "a game id other than <SERIAL>_<CRC>",
        })?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game content of an install that is gone",
        })?;
        let game = content::Game {
            target: &self.name,
            id: game,
            folders: location.folders(),
            shipped: &|| self.shipped_patches(&location),
        };
        content::stage(&game, files, source, content)
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        if file != GAME_FILE {
            return Err(Unsupported {
                what: "a per-game file other than GameSettings.ini",
            });
        }
        game::check(game).map_err(|_| Unsupported {
            what: "a game id other than <SERIAL>_<CRC>",
        })?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        Ok(location.folders().game_settings.join(format!("{game}.ini")))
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
        // Observed on the v2.9.219 AppImage, on a scratch config: the Qt build starts in a nested
        // display and SIGTERM to its `pcsx2-qt` process ends it with exit 0. A config without
        // `SettingsVersion` equal to PCSX2's (`VMManager::Internal::CheckSettingsVersion`) is
        // started from defaults, and the setup wizard waits for an answer while
        // `SetupWizardIncomplete` is true; `CheckAtStartup` keeps the updater from asking.
        let ui = |key| NativeKey::new(CONFIG, Some("UI"), key);
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            vec![
                (ui("SettingsVersion"), Value::Integer(1)),
                (ui("SetupWizardIncomplete"), Value::Boolean(false)),
                (
                    NativeKey::new(CONFIG, Some("AutoUpdater"), "CheckAtStartup"),
                    Value::Boolean(false),
                ),
            ],
        ))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
    }

    fn place_content(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        // A `.pnach` is named after its game, so there is no file name for one without a game.
        Err(Unsupported {
            what: "a .pnach without a game",
        }
        .into())
    }
}
