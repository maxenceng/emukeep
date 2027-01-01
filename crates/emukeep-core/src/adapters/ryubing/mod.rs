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

pub(super) const LAYOUT_SYSTEMS: &[&str] = &[layout::SYSTEM];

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

const CONFIG: &str = "Config.json";

const PROBE_INPUT: &str = "emukeep-probe";

pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

pub(super) fn game_key_problem(key: &NativeKey) -> Option<String> {
    globals::problem(key)
}

fn game_scope(id: &str) -> Scope {
    Scope::Game {
        id: id.to_owned(),
        label: None,
    }
}

#[derive(Debug, Clone)]
pub struct RyubingAdapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
}

impl RyubingAdapter {
    pub fn new(name: &str, host: Host) -> Self {
        Self::with_runtime(name, host, Arc::new(RunsImage))
    }

    pub fn with_runtime(name: &str, host: Host, runtime: Arc<dyn AppImageRuntime>) -> Self {
        Self {
            name: name.to_owned(),
            host,
            runtime,
        }
    }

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
        let named: Vec<&str> = run
            .games
            .iter()
            .filter(|(_, files)| !files.settings.is_empty())
            .map(|(id, _)| id.as_str())
            .collect();
        games::other_files(&location, &named, run.entries)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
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

    fn id_rules(&self, install: &Install) -> Result<IdRules, AdapterError> {
        let tables = version::ryubing()?;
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
        Err(Unsupported {
            what: "a mod or a cheat without a game",
        }
        .into())
    }
}
