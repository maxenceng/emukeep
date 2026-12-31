//! The Ryubing adapter: the Nintendo Switch emulator (the Ryujinx fork), as the tarball EmuDeck
//! unpacks, an AppImage, the Flatpak or a native install keeps it.
//!
//! Its settings are one JSON file, `Config.json`, global and per game: a game's file is a whole
//! copy that Ryubing reads instead of the global one ([`games`]). What each key holds, and which
//! names an enum key takes at each version, is checked before a value is written ([`entries`]).
//! Mods and cheats are content ([`mods`], [`cheats`]).

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    InstallKind, Mirrored, OpenFile, ProbeRecipe, Run, RunState, StartMode, Unsupported,
    WriteMoment, read_file,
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
use crate::intent::{Content, NativeEntry, NativeKey, Scope, SemanticEntry};
use crate::layout::LayoutPlan;

/// The systems whose layouts the adapter renders.
pub(super) const LAYOUT_SYSTEMS: &[&str] = &[layout::SYSTEM];

/// The motion sources Ryubing's layout writes: the pad's sensors (`GamepadDriver`), a DSU server
/// (`CemuHook`), or none.
pub(super) const MOTION_SOURCES: &[Motion] = &[Motion::Pad, Motion::Dsu, Motion::Off];

mod binary;
mod bindings;
mod cheats;
mod display;
mod entries;
mod game;
mod games;
mod globals;
mod installs;
mod keys;
mod layout;
mod mods;
mod prune;
mod schema;
mod unplug;

/// The one logical file, which is the global config and, under a game, that game's.
const CONFIG: &str = "Config.json";

/// What `--list-input-ids` is given when a build is probed: Ryubing asks for an input argument
/// and loads, migrates and saves its config before it looks at it.
const PROBE_INPUT: &str = "emukeep-probe";

/// The native keys a semantic entry of Ryubing writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// Why `id` is not a Ryubing title id, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// Why `key` cannot be set for one game, when Ryubing reads it from the global file only.
pub(super) fn game_key_problem(key: &NativeKey) -> Option<String> {
    globals::problem(key)
}

fn game_scope(id: &str) -> Scope {
    Scope::Game {
        id: id.to_owned(),
        label: None,
    }
}

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct RyubingAdapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
}

impl RyubingAdapter {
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

    /// Where `install` is, with Ryubing's own folders.
    fn location(&self, install: &Install) -> Option<installs::Location> {
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
    }

    fn located(&self, install: &Install) -> Result<installs::Location, AdapterError> {
        self.location(install)
            .ok_or_else(|| AdapterError::NoInstall {
                target: self.name.clone(),
            })
    }

    fn not_a_title_id() -> Unsupported {
        Unsupported {
            what: "a game id other than a base title id",
        }
    }
}

impl Adapter for RyubingAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::RYUBING)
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
        let Some(table) = version::ryubing()?.sdl(install.version.as_ref()) else {
            return Ok(None);
        };
        Ok(self
            .location(install)
            .map(|location| SdlSource::new(table, &location.shipped())))
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let path = self.file_path(install, file)?;
        let original = read_file(&self.name, file, &path)?;
        let codec = codec::open(Format::Json, file, &original)?;
        Ok(OpenFile {
            path,
            original,
            codec,
        })
    }

    fn game_settings(&self) -> GameSettings {
        // A game has one file, but `One` would open it for a game with only content to place, and
        // a new one would cut the game off from the global config.
        GameSettings::Several
    }

    fn per_game_files(&self, install: &Install) -> Result<Option<super::PerGame>, AdapterError> {
        self.prune_files(install)
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        if file != CONFIG {
            return Err(Unsupported {
                what: "a per-game file other than Config.json",
            });
        }
        game::check(game).map_err(|_| Self::not_a_title_id())?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        Ok(location.game_file(game))
    }

    fn open_game(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<OpenFile, AdapterError> {
        let path = self.game_file(install, game, file)?;
        match read_file(&self.name, file, &path) {
            Ok(original) => {
                let codec = codec::open(Format::Json, file, &original)?;
                Ok(OpenFile {
                    path,
                    original,
                    codec,
                })
            }
            // Ryubing would read the global config for this game until the file exists, so the
            // new file starts as a copy of it.
            Err(AdapterError::NotFound { .. }) => {
                let global = read_file(&self.name, file, &self.file_path(install, file)?)?;
                games::new_file(&path, &global)
            }
            Err(err) => Err(err),
        }
    }

    fn check_entries(
        &self,
        install: &Install,
        entries: &[&NativeEntry],
    ) -> Result<Vec<String>, AdapterError> {
        let location = self.located(install)?;
        entries::Judge {
            target: &self.name,
            location: &location,
            install,
            tables: version::ryubing()?,
        }
        .check(entries)
    }

    fn inherited(
        &self,
        global: &[NativeEntry],
        game: &str,
        own: &[&NativeEntry],
    ) -> Result<Mirrored, AdapterError> {
        Ok(games::inherited(global, game, own))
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
        game::check(game).map_err(|_| Self::not_a_title_id())?;
        let location = self.located(install)?;
        let game = mods::Game {
            target: &self.name,
            id: game,
            location: &location,
        };
        match content {
            Content::Place(relative) if source.join(relative).is_dir() => {
                mods::place(&game, files, source, relative)
            }
            Content::Place(relative) => cheats::place(&game, files, source, relative),
            Content::Enable(enabling) => {
                let name = &enabling.name;
                if mods::folder_of(&game, files, name)?.is_some()
                    && cheats::has(&game, files, name)?
                {
                    return Err(AdapterError::ContentRefused {
                        target: self.name.clone(),
                        name: name.clone(),
                        reason: format!(
                            "is both a mod and a cheat of game {}, so it could mean either: rename the mod's folder",
                            game.id
                        ),
                    });
                }
                if mods::enable(&game, files, name)? || cheats::enable(&game, files, name)? {
                    return Ok(());
                }
                Err(AdapterError::ContentNotFound {
                    target: self.name.clone(),
                    game: game.id.to_owned(),
                    name: name.clone(),
                })
            }
        }
    }

    fn stage_global_content(
        &self,
        _install: &Install,
        _files: &mut GlobalFiles,
        _source: &Path,
        content: &Content,
    ) -> Result<(), AdapterError> {
        let name = match content {
            Content::Place(relative) => relative.display().to_string(),
            Content::Enable(enabling) => enabling.name.clone(),
        };
        Err(AdapterError::ContentRefused {
            target: self.name.clone(),
            name,
            reason:
                "a mod or a cheat belongs to a game's title id: name the game, as [game.<title id>]"
                    .to_owned(),
        })
    }

    fn check_run(&self, install: &Install, run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        if run.entries.is_empty() {
            return Ok(Vec::new());
        }
        let location = self.located(install)?;
        // A game with only content has its settings left as they are, as one not named has.
        let named: Vec<&str> = run
            .games
            .iter()
            .filter(|(_, files)| !files.settings.is_empty())
            .map(|(id, _)| id.as_str())
            .collect();
        games::other_files(&location, &named, run.entries)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // A native install and the tarball go by the binary's name (`Ryujinx`, or `ryujinx` as
        // packages name it), the Flatpak by its app id, and an AppImage, whose command name is
        // `AppRun`, by the executable inside it, whatever the AppImage is called.
        [
            run_state(processes, Some(installs::BINARY), None),
            run_state(processes, Some("ryujinx"), None),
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

    fn first_run_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        if install.kind == InstallKind::Flatpak {
            return Err(Unsupported {
                what: "a first run of the Flatpak, whose start goes through a wrapper that is not read,",
            });
        }
        self.probe_recipe(install)
    }

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        if self.location(install).is_none() {
            return Err(Unsupported {
                what: "probing an install that is gone",
            });
        }
        if install.kind == InstallKind::Flatpak {
            return Err(Unsupported {
                what: "probing the Flatpak: its start goes through a wrapper that is not read, so where it keeps its config is not known",
            });
        }
        // Read from Ryubing's source and observed on Canary 1.4.15: a bare `--no-gui` prints help and exits
        // without loading the config, so `--list-input-ids` is given, which loads, migrates and
        // saves `Config.json` and then needs a video device. With SDL's dummy video driver it
        // stays up and SIGTERM ends it with the config intact. Given a config, it writes at its start
        // only when it migrates it.
        Ok(
            ProbeRecipe::new(StartMode::NoDisplay, CloseMethod::Sigterm, Vec::new())
                .with_args(["--no-gui", "--list-input-ids", PROBE_INPUT])
                .with_env("SDL_VIDEO_DRIVER", "dummy")
                .writing(WriteMoment::MaybeAtStart),
        )
    }

    fn bindings(&self, install: &Install) -> Result<Bindings, Unsupported> {
        let location = self.location(install).ok_or(Unsupported {
            what: "pad bindings of an install that is gone",
        })?;
        let global = self.file_path(install, CONFIG).map_err(|_| Unsupported {
            what: "pad bindings of an install with no Config.json",
        })?;
        Ok(bindings::read(&location, &global))
    }

    fn stage_binding_fixes(
        &self,
        install: &Install,
        fixes: &[BindingFix],
    ) -> Result<Vec<StagedFile>, AdapterError> {
        let location = self.located(install)?;
        let global = self.file_path(install, CONFIG)?;
        bindings::stage_fixes(&self.name, &location, &global, fixes)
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

    fn layout_needs_pad_id(&self) -> bool {
        true
    }

    fn launched_game(
        &self,
        rom: Option<&std::path::Path>,
        args: &[String],
    ) -> Result<Option<String>, AdapterError> {
        Ok(crate::adapters::launched::switch_title_id_of(rom, args)
            .map(|id| id.to_ascii_lowercase()))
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
        RyubingAdapter::stage_layout_game(self, install, game, plan, files)
    }

    fn id_rules(&self, install: &Install) -> Result<IdRules, Unsupported> {
        // A build whose version is not known, or newer than the tables, takes the newest form.
        let tables = version::ryubing().map_err(|_| Unsupported {
            what: "a pad id while the version table shipped for ryubing does not parse",
        })?;
        let form = install
            .version
            .as_ref()
            .and_then(|version| match tables.id_form("controller", version) {
                version::Lookup::Found(row) => Some(row.form.as_str()),
                _ => None,
            })
            .unwrap_or("sdl3");
        Ok(IdRules {
            controller: match form {
                "sdl2" => ControllerIdForm::RyubingSdl2,
                _ => ControllerIdForm::RyubingSdl3,
            },
        })
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        // A mod and a cheat belong to a game's title id: there is none without a game.
        Err(Unsupported {
            what: "a mod or a cheat without a game",
        }
        .into())
    }
}
