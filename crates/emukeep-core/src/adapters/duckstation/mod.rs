//! The DuckStation adapter: PlayStation, as an AppImage, the Flatpak and a native install keep it.

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    OpenFile, OtherConfig, ProbeRecipe, Run, RunState, StartMode, Unsupported, read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::bindings::{Bindings, read_sdl_index};
use super::build::Build;
use super::codec::{self, Format};
use super::content::{Resources, Unreadable};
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

mod binary;
mod cht;
mod content;
mod discs;
mod discsets;
mod display;
mod game;
mod ini;
mod installs;
mod keys;
mod layout;
mod prune;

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
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
    }

    /// The folder of the games' settings files of `install`, for `game`'s `file`, once both are
    /// ones DuckStation has: its `GameSettings.ini` and a serial.
    fn game_folder(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<(installs::Location, PathBuf), AdapterError> {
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
        let folder = location.folders()?.game_settings;
        Ok((location, folder))
    }

    /// The settings file DuckStation reads for `game`, which is its serial, judged by `text`:
    /// the files on disk, or as a run leaves them.
    fn settings_file(
        &self,
        install: &Install,
        game: &str,
        text: &dyn Fn(&Path) -> String,
    ) -> Result<PathBuf, AdapterError> {
        let (location, folder) = self.game_folder(install, game, GAME_FILE)?;
        discs::settings_file(&self.name, game, &folder, &self.discsets(&location), text)
    }

    /// Reads what `location` says of the disc sets.
    fn discsets<'a>(
        &'a self,
        location: &'a installs::Location,
    ) -> impl Fn() -> Result<Arc<Vec<u8>>, Unreadable> + 'a {
        move || {
            self.resources
                .bytes(&location.resource(installs::Shipped::DiscSets))
        }
    }
}

impl Adapter for DuckstationAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::DUCKSTATION)
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        Some(installs::APP_ID)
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

    fn sdl_source(&self, install: &Install) -> Result<Option<SdlSource>, TableError> {
        let Some(table) = version::duckstation()?.sdl(install.version.as_ref()) else {
            return Ok(None);
        };
        Ok(self
            .location(install)
            .map(|location| SdlSource::new(table, &location.sdl_shipped())))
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
        // A later disc's own file opens like any other: whether DuckStation reads it depends on
        // what the run leaves in the first disc's file, which `check_run` judges.
        let (location, folder) = self.game_folder(install, game, file)?;
        discs::first_disc(&self.name, game, &self.discsets(&location))?;
        let path = folder.join(format!("{game}.ini"));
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
        if file != GAME_FILE {
            return Err(Unsupported {
                what: "a per-game file other than GameSettings.ini",
            });
        }
        self.settings_file(install, game, &|path| Run::empty().text(path))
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
        run: &Run<'_>,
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
            config: run.text(&location.config()),
            zip: &|shipped| self.resources.zip(&location.resource(shipped)),
        };
        content::stage(&game, files, source, content)
    }

    /// Refuses a run that writes the settings of a later disc of a set DuckStation reads from
    /// its first disc's file, as the run leaves that file. A game whose settings file the run
    /// does not change, one with only a `.cht` placed, is fine.
    fn check_run(&self, install: &Install, run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        for (game, files) in run.games {
            if files.settings_file()?.changed() {
                self.settings_file(install, game, &|path| run.text(path))?;
            }
        }
        Ok(Vec::new())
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

    fn read_build(&self, path: &Path) -> Result<Build, AdapterError> {
        installs::read_build(path, self.runtime.as_ref())
    }

    fn main_config(&self) -> Option<&'static str> {
        Some(CONFIG)
    }

    fn first_run_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        // DuckStation fills in its defaults, pad bindings among them, only when there is no
        // `settings.ini`, so the probe's seeds are not written.
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            Vec::new(),
        ))
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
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
        DuckstationAdapter::stage_layout_game(self, install, game, plan, files)
    }

    fn bindings(&self, install: &Install) -> Result<Bindings, Unsupported> {
        Ok(read_sdl_index(install, CONFIG))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        Err(Unsupported {
            what: "a .cht without a game",
        }
        .into())
    }
}
