//! The Eden adapter: Nintendo Switch, as an AppImage, the Flatpak and a native install keep it.

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    OpenFile, ProbeRecipe, Run, RunState, StartMode, Unsupported, WriteMoment, new_document,
    read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::bindings::{BindingFix, Bindings, ControllerIdForm, StagedFile};
use super::build::Build;
use super::codec::{self, Format};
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

/// The motion sources Eden's layout writes: the pad's sensors (`<device>,motion:0`), a DSU server
/// (`engine:cemuhookudp`), or none.
pub(super) const MOTION_SOURCES: &[Motion] = &[Motion::Pad, Motion::Dsu, Motion::Off];

mod addons;
mod binary;
mod bindings;
mod display;
mod game;
mod installs;
mod keys;
mod layout;
mod mapping;
mod mods;
mod prune;
mod sections;
mod switch;
mod unplug;

/// The logical file of a game's own settings, which is `custom/<TITLEID>.ini` of the game.
const GAME_FILE: &str = "custom.ini";

/// The logical file of the main config.
const CONFIG: &str = "qt-config.ini";

/// The native keys a semantic entry of Eden writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// Why `id` is not an Eden title id, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// Why `key` cannot be set for one game, when Eden reads its section only from the global file.
pub(super) fn game_key_problem(key: &NativeKey) -> Option<String> {
    sections::problem(key)
}

/// Whether enabling a mod rewrites `key`: every key of `qt-config.ini [DisabledAddOns]`.
pub(super) fn enabling_owns(key: &NativeKey) -> bool {
    key.file == CONFIG && key.section.as_deref() == Some(addons::SECTION)
}

pub use switch::SwitchContent;

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct EdenAdapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
}

impl EdenAdapter {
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

    /// Where `install` is, with Eden's own folders.
    fn location(&self, install: &Install) -> Option<installs::Location> {
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
    }
}

fn not_a_title_id() -> Unsupported {
    Unsupported {
        what: "a game id other than a base title id",
    }
}

impl Adapter for EdenAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::EDEN)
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
        let Some(table) = version::eden()?.sdl(install.version.as_ref()) else {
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
        let codec = codec::open(Format::QtIni, file, &original)?;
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
        let codec = codec::open(Format::QtIniGame, file, &original)?;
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
        run: &Run<'_>,
    ) -> Result<(), AdapterError> {
        game::check(game).map_err(|_| not_a_title_id())?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game content of an install that is gone",
        })?;
        let game = mods::Game {
            target: &self.name,
            id: game,
            load: location.load_folder(run.staged(&location.config()))?,
            config: location.config(),
        };
        mods::stage(&game, files, source, content, run)
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        if file != GAME_FILE {
            return Err(Unsupported {
                what: "a per-game file other than custom.ini",
            });
        }
        game::check(game).map_err(|_| not_a_title_id())?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        Ok(location.game_file(game))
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

    fn new_config(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let path = self.file_path(install, file)?;
        new_document(Format::QtIni, file, path, "")
    }

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        // Read from Eden's source, as its research records: the Qt build starts in a nested
        // display and SIGTERM closes it. Without its config folder it offers to import another
        // emulator's (`user_data_migration.cpp`), without `keys/` it asks to install them on
        // every start (`main_window.cpp`) and `check_for_updates` defaults to true.
        let location = self.location(install).ok_or(Unsupported {
            what: "probing an install that is gone",
        })?;
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            vec![(
                NativeKey::new(CONFIG, Some("UI"), "check_for_updates"),
                Value::Boolean(false),
            )],
        )
        .creating(location.config_folder())
        // Eden writes the title and console keys it works out into `keys/` on every start
        // (`key_manager.cpp`, `*.keys_autogenerated`).
        .linking(location.keys(), "keys", &["_autogenerated"])
        .writing(WriteMoment::AtStart))
    }

    fn bindings(&self, install: &Install) -> Result<Bindings, Unsupported> {
        Ok(bindings::read(install))
    }

    fn stage_binding_fixes(
        &self,
        install: &Install,
        fixes: &[BindingFix],
    ) -> Result<Vec<StagedFile>, AdapterError> {
        bindings::stage_fixes(&self.name, install, fixes)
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

    fn layout_needs_pad_id(&self) -> bool {
        true
    }

    fn game_id_problem(&self, id: &str) -> Option<String> {
        game::check(id).err()
    }

    fn launched_game(
        &self,
        rom: Option<&std::path::Path>,
        args: &[String],
    ) -> Result<Option<String>, AdapterError> {
        Ok(crate::adapters::launched::switch_title_id_of(rom, args))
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
        EdenAdapter::stage_layout_game(self, install, game, plan, files)
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Ok(IdRules {
            controller: ControllerIdForm::EdenParam,
        })
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        // A mod is a folder of a game's `load/<TITLEID>`: there is none without a game.
        Err(Unsupported {
            what: "a mod without a game",
        }
        .into())
    }
}
