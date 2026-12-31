//! The PCSX2 adapter: PlayStation 2, as an AppImage, the Flatpak and a native install keep it.

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    OpenFile, ProbeRecipe, Run, RunState, StartMode, Unsupported, WriteMoment, read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::bindings::{Bindings, read_sdl_index};
use super::build::Build;
use super::codec::{self, Format};
use super::content::Resources;
use super::display::ProfileEntries;
use super::host::Host;
use super::locate;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::sdl::SdlSource;
use super::version;
use crate::display::Matched;
use crate::intent::{Content, NativeKey, SemanticEntry, Value};
use crate::layout::LayoutPlan;

/// The systems whose layouts the adapter renders.
pub(super) const LAYOUT_SYSTEMS: &[&str] = &[layout::SYSTEM];

/// The motion sources the layout writes: none, as the systems it renders have no motion.
pub(super) const MOTION_SOURCES: &[Motion] = &[];

mod content;
mod display;
mod game;
mod ini;
mod installs;
mod keys;
mod layout;
mod pnach;
mod prune;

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
    /// The patches PCSX2 ships, read once: reading them out of an AppImage runs its runtime.
    resources: Resources,
}

impl Pcsx2Adapter {
    /// Where `install` is, with PCSX2's own folders. An AppImage is told from another by its
    /// version when their files are the same, which is one data root for all of them.
    fn location(&self, install: &Install) -> Option<installs::Location> {
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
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
            resources: Resources::new(runtime.clone()),
            runtime,
        }
    }
}

impl Adapter for Pcsx2Adapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::PCSX2)
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        Some(installs::FLATPAK_ID)
    }

    fn installs(&self) -> Vec<Install> {
        installs::locations(&self.host)
            .iter()
            .map(|location| location.install(self.runtime.as_ref()))
            .collect()
    }

    fn sdl_source(&self, install: &Install) -> Result<Option<SdlSource>, TableError> {
        let Some(table) = version::pcsx2()?.sdl(install.version.as_ref()) else {
            return Ok(None);
        };
        Ok(self
            .location(install)
            .map(|location| SdlSource::new(table, &location.shipped())))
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

    fn game_settings(&self) -> GameSettings {
        GameSettings::One(GAME_FILE)
    }

    fn per_game_files(&self, install: &Install) -> Result<Option<super::PerGame>, AdapterError> {
        self.prune_files(install)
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
        install: &Install,
        game: &str,
        files: &mut GameFiles,
        source: &Path,
        content: &Content,
        _run: &Run<'_>,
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
            folders: location.folders()?,
            shipped: &|| self.resources.zip(&location.shipped_patches()),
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
        let folders = location.folders().map_err(|_| Unsupported {
            what: "per-game files while PCSX2.ini, which says where they are, cannot be read",
        })?;
        Ok(folders.game_settings.join(format!("{game}.ini")))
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

    fn read_build(&self, path: &Path) -> Result<Build, AdapterError> {
        installs::read_build(path, self.runtime.as_ref())
    }

    fn main_config(&self) -> Option<&'static str> {
        Some(CONFIG)
    }

    fn first_run_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        // PCSX2 writes its defaults only when there is no `PCSX2.ini`: with the probe's seeds in
        // one it saves those and little else, and without `SettingsVersion` its next start waits
        // in a message box. So it is started with no config at all, and writes at its start.
        Ok(
            ProbeRecipe::new(StartMode::NestedDisplay, CloseMethod::Sigterm, Vec::new())
                .writing(WriteMoment::AtStart),
        )
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        // Observed on the v2.9.219 AppImage, on a scratch config: the Qt build starts in a nested
        // display and SIGTERM to its `pcsx2-qt` process ends it with exit 0. A config without
        // `SettingsVersion` equal to PCSX2's (`VMManager::Internal::CheckSettingsVersion`) is
        // started from defaults, and the setup wizard waits for an answer while
        // `SetupWizardIncomplete` is true; `CheckAtStartup` keeps the updater from asking.
        // Given a config, it writes at its start only when it migrates it.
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
        )
        .writing(WriteMoment::MaybeAtStart))
    }

    fn display_entries(
        &self,
        install: &Install,
        display: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        self.display(install, display)
    }

    fn layout_systems(&self) -> &'static [&'static str] {
        LAYOUT_SYSTEMS
    }

    fn renders_hotkeys(&self) -> bool {
        true
    }

    fn game_id_problem(&self, id: &str) -> Option<String> {
        game::check(id).err()
    }

    fn stage_layout(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        self.stage_layouts(install, plan, files)
    }

    fn stage_layout_game(
        &self,
        install: &Install,
        game: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        Pcsx2Adapter::stage_layout_game(self, install, game, plan, files)
    }

    fn bindings(&self, install: &Install) -> Result<Bindings, Unsupported> {
        Ok(read_sdl_index(install, CONFIG))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        // A `.pnach` is named after its game, so there is no file name for one without a game.
        Err(Unsupported {
            what: "a .pnach without a game",
        }
        .into())
    }
}
