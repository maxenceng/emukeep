//! The Dolphin adapter: GameCube and Wii, as the Flatpak and a native install keep them.

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    OpenFile, ProbeRecipe, Run, RunState, StartMode, Unsupported, new_document, read_file,
};
use super::appimage::RunsImage;
use super::bindings::{BindingFix, Bindings, ControllerIdForm, StagedFile};
use super::build::Build;
use super::codec::{self, Format};
use super::display::ProfileEntries;
use super::host::Host;
use super::locate;
use super::process::{ProcessList, run_state, worse};
use super::sdl::SdlSource;
use super::version;
use crate::display::Matched;
use crate::intent::{Content, NativeKey, SemanticEntry, Value};

use crate::layout::LayoutPlan;
use keys::GAME_FILE;

/// The systems whose layouts the adapter renders.
pub(super) const LAYOUT_SYSTEMS: &[&str] = layout::SYSTEM_NAMES;

/// The motion sources Dolphin's layout writes: the pad's own sensors through SDL, or none. A DSU
/// server is not, as Dolphin names its device after what the server reports, which emukeep
/// cannot know before Dolphin runs.
pub(super) const MOTION_SOURCES: &[Motion] = &[Motion::Pad, Motion::Off];

/// What the Qt and no-GUI builds are called in the process list.
const PROCESSES: [&str; 2] = ["dolphin-emu", "dolphin-emu-nogui"];

mod bindings;
mod codes;
mod content;
mod display;
mod game;
mod installs;
mod keys;
mod layout;
mod plugging;
mod prune;

/// The native keys a semantic entry of Dolphin writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// Why `id` is not a Dolphin Game ID, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct DolphinAdapter {
    name: String,
    host: Host,
}

impl DolphinAdapter {
    /// What the install `install` is, with Dolphin's own dirs.
    fn found(&self, install: &Install) -> Option<installs::Found> {
        // No Dolphin install is an AppImage, so no version is ever read to tell two apart.
        locate::find(installs::detect(&self.host), install, &RunsImage)
    }

    pub fn new(name: &str, host: Host) -> Self {
        Self {
            name: name.to_owned(),
            host,
        }
    }

    /// The key that lets Dolphin change to the next disc of a playlist by itself, when the game
    /// asks for it: `Dolphin.ini [Core] AutoDiscChange`.
    pub fn disc_switch_key() -> NativeKey {
        NativeKey::new("Dolphin.ini", Some("Core"), "AutoDiscChange")
    }
}

impl Adapter for DolphinAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::DOLPHIN)
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        Some(installs::FLATPAK_ID)
    }

    fn installs(&self) -> Vec<Install> {
        installs::detect(&self.host)
            .into_iter()
            .map(|found| found.install)
            .collect()
    }

    fn sdl_source(&self, install: &Install) -> Result<Option<SdlSource>, TableError> {
        let Some(table) = version::dolphin()?.sdl(install.version.as_ref()) else {
            return Ok(None);
        };
        Ok(self
            .found(install)
            .map(|found| SdlSource::new(table, &found.sdl)))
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

    fn launched_game(
        &self,
        rom: Option<&std::path::Path>,
        _args: &[String],
    ) -> Result<Option<String>, AdapterError> {
        rom.map_or(Ok(None), game::id_in_disc)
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
        DolphinAdapter::stage_layout_game(self, install, game, plan, files)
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
            what: "a game id other than the 6-character Game ID",
        })?;
        let found = self.found(install).ok_or(Unsupported {
            what: "per-game content of an install that is gone",
        })?;
        content::stage(
            &self.name,
            &found,
            game,
            files.settings_file_mut()?,
            source,
            content,
        )
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        if file != GAME_FILE {
            return Err(Unsupported {
                what: "a per-game file other than GameSettings.ini",
            });
        }
        game::check(game).map_err(|_| Unsupported {
            what: "a game id other than the 6-character Game ID",
        })?;
        let found = self.found(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        Ok(found.game_settings.join(format!("{game}.ini")))
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // The Qt build, the no-GUI build and the Flatpak app.
        PROCESSES
            .iter()
            .map(|name| run_state(processes, Some(name), None))
            .chain([run_state(processes, None, Some(installs::FLATPAK_ID))])
            .fold(RunState::NotRunning, worse)
    }

    fn read_build(&self, path: &Path) -> Result<Build, AdapterError> {
        installs::read_build(path)
    }

    fn main_config(&self) -> Option<&'static str> {
        Some("Dolphin.ini")
    }

    fn new_config(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let path = self.file_path(install, file)?;
        new_document(Format::Ini, file, path, "")
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        // Observed on the Flatpak, which has no `dolphin-emu-nogui`: the Qt build starts in a
        // nested display, writes its configs, and SIGTERM makes it save and exit. Without the
        // seed it asks about analytics and waits.
        let analytics = |key| NativeKey::new("Dolphin.ini", Some("Analytics"), key);
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            vec![
                (analytics("PermissionAsked"), Value::Boolean(true)),
                (analytics("Enabled"), Value::Boolean(false)),
            ],
        ))
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Ok(IdRules {
            controller: ControllerIdForm::DolphinDevice,
        })
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        Err(Unsupported {
            what: "placing content",
        }
        .into())
    }
}
