//! The RetroArch adapter: the frontend's own `retroarch.cfg`, and what it keeps per core, per
//! content folder and per game in files named after the core.
//!
//! A core is a logical file of its own: `<Core>.cfg` overrides `retroarch.cfg` for the core,
//! `<Core>.opt` holds the core's options and `<Core>.rmp` its input remaps, and a content folder
//! has `<Core>/<folder>.<ext>`. Under a game, `<Core>.<ext>` is the game's own file. RetroArch
//! reads one options file and one remap file, the narrowest it finds, and never merges them, so
//! the adapter keeps a new narrower file as a copy of the wider one and carries the intent's
//! wider entries into the narrower files the intent names ([`Adapter::mirror`] for folders,
//! [`Adapter::inherited`] for games).

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    Mirrored, OpenFile, ProbeRecipe, Run, RunState, StartMode, Unsupported, read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::bindings::Bindings;
use super::build::Build;
use super::codec::{self, Format};
use super::display::ProfileEntries;
use super::host::Host;
use super::locate;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::sdl::SdlSource;
use super::version;
use crate::display::Matched;
use crate::intent::{Content, NativeEntry, NativeKey, Scope, SemanticEntry, Value};
use crate::layout::LayoutPlan;

mod binary;
mod bindings;
mod checks;
mod content;
mod cores;
mod display;
mod folders;
mod game;
mod installs;
mod keys;
mod kv;
mod layout;
mod names;
mod paths;
mod prune;
mod refuse;
mod saves;
mod shadow;

pub use saves::{ContentFolder, ContentKind};

use names::{CONFIG, Logical};
use paths::Setup;

/// The systems whose layouts the adapter renders.
pub(super) const LAYOUT_SYSTEMS: &[&str] = &[layout::SYSTEM];

/// The motion sources the layout writes: none, as the systems it renders have no motion.
pub(super) const MOTION_SOURCES: &[Motion] = &[];

/// The native keys a semantic entry of RetroArch writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// Why `id` is not a RetroArch native id, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct RetroArchAdapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
}

impl RetroArchAdapter {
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

impl RetroArchAdapter {
    /// The joypad driver `install`'s `retroarch.cfg` names; `None` when it names none or the file
    /// is not there yet.
    fn joypad_driver(&self, install: &Install) -> Result<Option<String>, AdapterError> {
        let Some(path) = install.files.get(CONFIG) else {
            return Ok(None);
        };
        if !path.exists() {
            return Ok(None);
        }
        let open = self.open(install, CONFIG)?;
        let key = NativeKey::new(CONFIG, None, "input_joypad_driver");
        Ok(match open.codec.get(&key)? {
            Some(Value::String(driver)) => Some(driver),
            _ => None,
        })
    }
}

impl Adapter for RetroArchAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::RETROARCH)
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

    /// The SDL of the joypad driver `retroarch.cfg` names: `sdl2` or `sdl3`, else none. A config
    /// that cannot be read is taken to name `sdl2`, EmuDeck's, so `doctor` still checks it rather
    /// than going quiet; one that is not there yet is RetroArch's default, `udev`.
    fn sdl_source(&self, install: &Install) -> Result<Option<SdlSource>, TableError> {
        let major = match self.joypad_driver(install) {
            Ok(Some(driver)) if driver == "sdl3" => 3,
            Ok(Some(driver)) if driver == "sdl2" => 2,
            Ok(_) => return Ok(None),
            Err(_) => 2,
        };
        let Some(table) = version::retroarch()?.sdl(install.version.as_ref()) else {
            return Ok(None);
        };
        let location = locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        );
        Ok(location.map(|location| SdlSource {
            major,
            ..SdlSource::new(table, &location.shipped())
        }))
    }

    fn file_path(&self, install: &Install, file: &str) -> Result<PathBuf, AdapterError> {
        let unknown = || AdapterError::UnknownFile {
            target: self.name.clone(),
            file: file.to_owned(),
        };
        match names::parse(file).map_err(|_| unknown())? {
            Logical::Config => install.files.get(CONFIG).cloned().ok_or_else(unknown),
            Logical::Named(named) => {
                let setup = self.setup(install)?;
                self.path_of(&setup, &named, named.stem())
            }
        }
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let unknown = || AdapterError::UnknownFile {
            target: self.name.clone(),
            file: file.to_owned(),
        };
        match names::parse(file).map_err(|_| unknown())? {
            Logical::Config => {
                let path = install.files.get(CONFIG).ok_or_else(unknown)?;
                let original = read_file(&self.name, file, path)?;
                let codec = codec::open(Format::RetroArchCfg, file, &original)?;
                Ok(OpenFile {
                    path: path.clone(),
                    original,
                    codec,
                })
            }
            Logical::Named(named) => {
                let setup = self.setup(install)?;
                let path = self.path_of(&setup, &named, named.stem())?;
                let seed = named
                    .folder
                    .as_ref()
                    .and_then(|_| self.core_file(&setup, &named));
                self.open_at(file, path, seed)
            }
        }
    }

    fn display_entries(
        &self,
        install: &Install,
        display: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        self.display(install, display)
    }

    fn per_game_files(&self, install: &Install) -> Result<Option<super::PerGame>, AdapterError> {
        self.prune_files(install)
    }

    fn game_settings(&self) -> GameSettings {
        GameSettings::Several
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        self.game_path(install, game, file)
            .map(|(_, _, path)| path)
            .map_err(|_| Unsupported {
                what: "a game's file RetroArch could read",
            })
    }

    fn open_game(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<OpenFile, AdapterError> {
        let (setup, named, path) = self.game_path(install, game, file)?;
        let seed = self.core_file(&setup, &named);
        self.open_at(file, path, seed)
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
        game::check(game).map_err(|reason| self.refused(game, reason))?;
        let setup = self.setup(install)?;
        let stage = content::Stage {
            target: &self.name,
            game,
            setup: &setup,
        };
        stage.place(files, source, content, run)
    }

    fn mirror(&self, entries: &[NativeEntry]) -> Result<Mirrored, AdapterError> {
        Ok(checks::core_wide_into_folders(entries))
    }

    fn inherited(
        &self,
        global: &[NativeEntry],
        game: &str,
        own: &[&NativeEntry],
    ) -> Result<Mirrored, AdapterError> {
        Ok(checks::core_wide_into_game(global, game, own))
    }

    fn check_run(&self, install: &Install, run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        if run.games.is_empty() && !run.entries.iter().any(|e| e.key.file != CONFIG) {
            return Ok(Vec::new());
        }
        let setup = self.setup(install)?;
        let config = run.text(&setup.location.cfg);
        if let Some(setting) = setup.folders.moved(&setup.location.folders(&config)) {
            return Err(self.refused(
                CONFIG,
                format!(
                    "the intent changes {setting}, which says where RetroArch keeps the files of \
                     its cores and games, and writes such files in the same run: set {setting} \
                     in retroarch.cfg first, then apply again"
                ),
            ));
        }
        let folder = setup
            .folders
            .config()
            .map_err(|why| self.refused(CONFIG, why))?;
        checks::ignored_files(&self.name, folder, &config, run)?;
        self.one_name_per_file(&setup, run)?;

        let mut wide = Vec::new();
        for entry in run.entries {
            if let Ok(Logical::Named(named)) = names::parse(&entry.key.file) {
                let path = self.path_of(&setup, &named, named.stem())?;
                wide.push(shadow::Placed { named, path, entry });
            }
        }
        let mut warnings = shadow::warnings(folder, &config, &wide, run);
        warnings.extend(shadow::copied(run));
        Ok(warnings)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // A native install goes by its binary's name, the Flatpak by its app id, and an
        // AppImage, whose command name is not the binary's, by the executable inside its mount.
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
        // In a nested display RetroArch needs no null drivers, which would otherwise stay in the
        // user's `retroarch.cfg`; it saves the file when it quits, as it does by default.
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            Vec::new(),
        ))
    }

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        // Started with no content, RetroArch opens its menu and saves `retroarch.cfg` when it
        // quits (`config_save_on_exit`), which is all a probe asks of it. With the null video and
        // audio drivers it needs no display and makes no sound, and SIGTERM quits it as the
        // menu's Quit does, saving first. It writes no per-core file without content. A build with
        // the Qt desktop menu aborts without a display unless that menu is off. A copied config
        // names the user's own folders by absolute path, and RetroArch writes its history lists
        // and its log file there, so both are off.
        self.location(install).ok_or(Unsupported {
            what: "probing an install that is gone",
        })?;
        let seed = |key: &str, value: Value| (NativeKey::new(CONFIG, None, key), value);
        Ok(ProbeRecipe::new(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            vec![
                seed("video_driver", Value::String("null".into())),
                seed("audio_driver", Value::String("null".into())),
                seed("config_save_on_exit", Value::Boolean(true)),
                seed("desktop_menu_enable", Value::Boolean(false)),
                seed("history_list_enable", Value::Boolean(false)),
                seed("log_to_file", Value::Boolean(false)),
            ],
        ))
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
        RetroArchAdapter::stage_layout_game(self, install, game, plan, files)
    }

    fn bindings(&self, install: &Install) -> Result<Bindings, Unsupported> {
        Ok(bindings::read(install))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        // A cheat file and a shader preset are named after their game: there is none without one.
        Err(Unsupported {
            what: "content without a game",
        }
        .into())
    }
}

/// The scope `Scope::Game` of `game`, for an entry carried into a game's file.
pub(super) fn game_scope(game: &str) -> Scope {
    Scope::Game {
        id: game.to_owned(),
        label: None,
    }
}
