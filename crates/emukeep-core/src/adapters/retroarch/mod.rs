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

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, IdRules, Install, Mirrored, OpenFile,
    ProbeRecipe, Run, RunState, StartMode, Unsupported, read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::codec::{self, Format};
use super::host::Host;
use super::locate;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::version::{self, VersionTables};
use crate::intent::{Content, NativeEntry, NativeKey, Scope, SemanticEntry, Value};

mod binary;
mod checks;
mod content;
mod cores;
mod folders;
mod game;
mod installs;
mod keys;
mod kv;
mod names;
mod refuse;
mod shadow;

use folders::Folders;
use names::{CONFIG, Kind, Logical, Named};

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

/// What an install's `retroarch.cfg` says of where things are.
struct Setup {
    location: installs::Location,
    folders: Folders,
    /// Where the core info files are.
    info: Vec<PathBuf>,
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

    /// Where `install` is, with RetroArch's own folders.
    fn location(&self, install: &Install) -> Option<installs::Location> {
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
    }

    /// The folders `install`'s `retroarch.cfg` names. A `retroarch.cfg` that is not there is not
    /// found: RetroArch makes it and its folders when it first runs, and nothing is made before.
    fn setup(&self, install: &Install) -> Result<Setup, AdapterError> {
        let location = self.location(install).ok_or(Unsupported {
            what: "files of an install that is gone",
        })?;
        let text = read_file(&self.name, CONFIG, &location.cfg)?;
        let folders = Folders::read(&location.cfg, &text, &location.base, &location.home).map_err(
            |message| AdapterError::Io {
                path: location.cfg.clone(),
                message,
            },
        )?;
        let mut info = folders.info().to_vec();
        info.extend(location.shipped_info());
        Ok(Setup {
            location,
            folders,
            info,
        })
    }

    fn refused(&self, file: impl ToString, reason: impl ToString) -> AdapterError {
        AdapterError::FileRefused {
            target: self.name.clone(),
            file: file.to_string(),
            reason: reason.to_string(),
        }
    }

    /// Where the file `stem` of `named`'s core and kind is, once the core is known to be one.
    fn path_of(&self, setup: &Setup, named: &Named, stem: &str) -> Result<PathBuf, AdapterError> {
        let label = named.to_string();
        let config = setup
            .folders
            .config()
            .map_err(|why| self.refused(&label, why))?;
        if !cores::known(&named.core, config, &setup.info) {
            return Err(self.refused(
                &label,
                format!(
                    "`{}` is not a core RetroArch knows: it has no folder in {} and no info file \
                     names it; check the spelling",
                    named.core,
                    config.display()
                ),
            ));
        }
        let folder = setup
            .folders
            .of(&named.core, named.kind)
            .map_err(|why| self.refused(&label, why))?;
        Ok(folder.join(named.with_stem(stem)))
    }

    /// Opens the file at `path`, which is made when it is saved. A new options or remaps file for
    /// a narrower level starts as a copy of the core's own, which RetroArch would read in its
    /// place (`seed`): RetroArch reads one such file and does not merge them, so one holding only
    /// the intent's entries would drop the rest.
    fn open_at(
        &self,
        label: &str,
        path: PathBuf,
        seed: Option<PathBuf>,
    ) -> Result<OpenFile, AdapterError> {
        let (original, text) = match read_file(&self.name, label, &path) {
            Ok(text) => (text.clone(), text),
            Err(AdapterError::NotFound { .. }) => {
                let text = match seed {
                    Some(seed) => match read_file(&self.name, label, &seed) {
                        Ok(text) => text,
                        Err(AdapterError::NotFound { .. }) => String::new(),
                        Err(err) => return Err(err),
                    },
                    None => String::new(),
                };
                (String::new(), text)
            }
            Err(err) => return Err(err),
        };
        let codec = codec::open(Format::RetroArchCfg, label, &text)?;
        Ok(OpenFile {
            path,
            original,
            codec,
        })
    }

    /// The core's own file of `named`'s kind, which a narrower new file is a copy of.
    fn core_file(&self, setup: &Setup, named: &Named) -> Option<PathBuf> {
        if named.kind == Kind::Cfg {
            return None;
        }
        let own = Named {
            folder: None,
            ..named.clone()
        };
        self.path_of(setup, &own, &own.core).ok()
    }

    /// A game's file of `file`, by the game's native id.
    fn game_path(
        &self,
        install: &Install,
        game: &str,
        file: &str,
    ) -> Result<(Setup, Named, PathBuf), AdapterError> {
        let named = match names::parse(file) {
            Ok(Logical::Named(named)) if named.folder.is_none() => named,
            _ => {
                return Err(Unsupported {
                    what: "a per-game file other than <Core>.cfg, <Core>.opt or <Core>.rmp",
                }
                .into());
            }
        };
        game::check(game).map_err(|reason| self.refused(file, reason))?;
        let setup = self.setup(install)?;
        let path = self.path_of(&setup, &named, game)?;
        Ok((setup, named, path))
    }
}

impl Adapter for RetroArchAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn version_tables(&self) -> Option<&VersionTables> {
        Some(version::retroarch())
    }

    /// The tables list `retroarch.cfg` and, once, every override file as `*.cfg`.
    fn table_key(&self, key: &NativeKey) -> NativeKey {
        match names::parse(&key.file) {
            Ok(Logical::Named(named)) if named.kind == Kind::Cfg => NativeKey {
                file: "*.cfg".to_owned(),
                ..key.clone()
            },
            _ => key.clone(),
        }
    }

    fn installs(&self) -> Vec<Install> {
        installs::locations(&self.host)
            .iter()
            .map(|location| location.install(self.runtime.as_ref()))
            .collect()
    }

    fn file_path(&self, install: &Install, file: &str) -> Option<PathBuf> {
        match names::parse(file).ok()? {
            Logical::Config => install.files.get(CONFIG).cloned(),
            Logical::Named(named) => {
                let setup = self.setup(install).ok()?;
                self.path_of(&setup, &named, named.stem()).ok()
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

    fn several_game_files(&self) -> bool {
        true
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

    fn check_run(&self, install: &Install, run: &Run<'_>) -> Result<(), AdapterError> {
        if run.own.is_empty() && run.games.iter().all(|(_, files)| files.settings.is_empty()) {
            return Ok(());
        }
        let setup = self.setup(install)?;
        checks::ignored_files(&self.name, &setup.location.cfg, run)
    }

    fn run_warnings(&self, install: &Install, run: &Run<'_>) -> Vec<String> {
        let Ok(setup) = self.setup(install) else {
            return Vec::new();
        };
        shadow::warnings(&setup.location.cfg, run)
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

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        // Started with no content, RetroArch opens its menu and saves `retroarch.cfg` when it
        // quits (`config_save_on_exit`), which is all a probe asks of it. With the null video and
        // audio drivers it needs no display and makes no sound, and SIGTERM quits it as the
        // menu's Quit does, saving first. It writes no per-core file without content.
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
            ],
        ))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, Unsupported> {
        Err(Unsupported { what: "id rules" })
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
