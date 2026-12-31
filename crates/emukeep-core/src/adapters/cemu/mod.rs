//! The Cemu adapter: Wii U, as an AppImage, the Flatpak and a native install keep it.
//!
//! The main config is `settings.xml` and a controller's bindings `controllerProfiles/*.xml`,
//! both XML. A game's own profile is `gameProfiles/<title id>.ini`, read the way Cemu's INI
//! reader does ([`ini`]); Cemu starts one from the profile it ships for the title when the user
//! has none. Graphic packs are global: placing one puts its folder under `graphicPacks/`, and
//! enabling one is an `<Entry>` of `settings.xml`, with the presets chosen ([`packs`]).

use crate::adapters::version::{ShippedTable, TableError};
use crate::layout::Motion;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::adapter::{
    Adapter, AdapterError, CloseMethod, GameFiles, GameSettings, GlobalFiles, IdRules, Install,
    OpenFile, ProbeRecipe, RunState, StartMode, Unsupported, new_document, read_file,
};
use super::appimage::{AppImageRuntime, RunsImage};
use super::bindings::{BindingFix, Bindings, ControllerIdForm, StagedFile};
use super::build::Build;
use super::codec::{self, Codec, Format};
use super::display::PackPresets;
use super::host::Host;
use super::locate;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::sdl::SdlSource;
use super::version::VersionScheme;
use crate::display::Matched;
use crate::intent::{Content, Enabling, NativeKey, SemanticEntry, Value};
use crate::layout::LayoutPlan;

mod binary;
mod bindings;
mod choose;
mod game;
mod ini;
mod installs;
mod keys;
mod layout;
mod packs;
mod profile;
mod prune;
mod rules;
mod unplug;
mod wiiu;

pub use choose::{AspectRatio, ChosenPresets, PixelSize, PresetChoice, PresetPick};
pub use rules::{GraphicPackPreset, GraphicPackRules};
pub use wiiu::WiiuStorage;

/// The systems whose layouts the adapter renders.
pub(super) const LAYOUT_SYSTEMS: &[&str] = &[layout::SYSTEM];

/// The motion sources Cemu's layout writes: the pad's sensors (`<motion>` of the SDL controller), a
/// DSU server (a `DSUController` beside it, as EmuDeck's gyro profile has), or none.
pub(super) const MOTION_SOURCES: &[Motion] = &[Motion::Pad, Motion::Dsu, Motion::Off];

/// The logical file of a game's own profile, which is `gameProfiles/<title id>.ini` of the
/// config folder.
const GAME_FILE: &str = "gameProfile.ini";

/// The logical file of the main config.
const CONFIG: &str = installs::CONFIG;

/// The native keys a semantic entry of Cemu writes.
pub(super) fn owned_keys(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    keys::owned(entry)
}

/// The preset categories a semantic entry of Cemu chooses.
pub(super) fn owned_presets(entry: SemanticEntry<'_>) -> Vec<String> {
    keys::owned_presets(entry)
}

/// Why `id` is not a Cemu title id, when it is not.
pub(super) fn check_game_id(id: &str) -> Result<(), String> {
    game::check(id)
}

/// Why content scoped to the game `id` is refused: Cemu's graphic packs are global.
pub(super) fn game_content_problem(id: &str) -> String {
    format!(
        "Cemu's graphic packs are global, whichever titles their rules.txt names: place or enable them for the target, not for game {id}"
    )
}

/// Whether enabling a pack rewrites `key`: the list of packs in `settings.xml`.
pub(super) fn enabling_owns(key: &NativeKey) -> bool {
    // A number picks one of several same-named elements: `content/0` is `content`.
    let list = |section: &str| {
        let mut names = section
            .split('/')
            .filter(|part| part.parse::<usize>().is_err())
            .skip_while(|part| *part == "content");
        names.next() == Some("GraphicPack")
    };
    key.file == CONFIG && key.section.as_deref().is_some_and(list)
}

/// A `settings.xml` with nothing set, as a first run's seeds are written into.
const EMPTY_CONFIG: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n</content>\n";

/// The adapter of the target called `name` in the intent.
#[derive(Debug, Clone)]
pub struct CemuAdapter {
    name: String,
    host: Host,
    runtime: Arc<dyn AppImageRuntime>,
}

impl CemuAdapter {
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

    /// Where `install` is, with Cemu's own folders.
    fn location(&self, install: &Install) -> Option<installs::Location> {
        locate::find(
            installs::locations(&self.host),
            install,
            self.runtime.as_ref(),
        )
    }

    fn open_xml(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let path = install
            .files
            .get(file)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: file.to_owned(),
            })?;
        let original = read_file(&self.name, file, path)?;
        let codec = codec::open(Format::Xml, file, &original)?;
        Ok(OpenFile {
            path: path.clone(),
            original,
            codec,
        })
    }
}

fn not_a_title_id() -> Unsupported {
    Unsupported {
        what: "a game id other than a base title id",
    }
}

impl Adapter for CemuAdapter {
    fn target(&self) -> &str {
        &self.name
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        None
    }

    fn version_scheme(&self) -> Option<VersionScheme> {
        Some(VersionScheme::Dotted)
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
        let Some(table) = super::version::cemu()?.sdl(install.version.as_ref()) else {
            return Ok(None);
        };
        Ok(self
            .location(install)
            .map(|location| SdlSource::new(table, &location.shipped())))
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        self.open_xml(install, file)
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
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        // A game with no profile of its own starts from the one Cemu ships for it, which Cemu
        // would otherwise read: the file is then not created unless an entry changes it.
        let original = match read_file(&self.name, file, &path) {
            Ok(text) => text,
            Err(AdapterError::NotFound { .. }) => location
                .shipped_profile(self.runtime.as_ref(), game)?
                .unwrap_or_default(),
            Err(err) => return Err(err),
        };
        let codec: Box<dyn Codec> = Box::new(profile::GameProfile::open(file, &original)?);
        Ok(OpenFile {
            path,
            original,
            codec,
        })
    }

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported> {
        if file != GAME_FILE {
            return Err(Unsupported {
                what: "a per-game file other than gameProfile.ini",
            });
        }
        game::check(game).map_err(|_| not_a_title_id())?;
        let location = self.location(install).ok_or(Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        Ok(location.game_file(game))
    }

    fn stage_global_content(
        &self,
        install: &Install,
        files: &mut GlobalFiles,
        source: &Path,
        content: &Content,
    ) -> Result<(), AdapterError> {
        let location = self.location(install).ok_or(Unsupported {
            what: "graphic packs of an install that is gone",
        })?;
        let config = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let context = packs::Packs {
            target: &self.name,
            data_folder: location.data_folder(),
            config: (CONFIG, config),
        };
        packs::stage(&context, files, source, content, &|| {
            packs::open_config(&self.name, CONFIG, config)
        })
    }

    fn display_presets(
        &self,
        install: &Install,
        files: &GlobalFiles,
        enabling: &Enabling,
        display: &Matched,
    ) -> Result<PackPresets, AdapterError> {
        let location = self.location(install).ok_or(Unsupported {
            what: "graphic packs of an install that is gone",
        })?;
        let config = install
            .files
            .get(CONFIG)
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: CONFIG.to_owned(),
            })?;
        let context = packs::Packs {
            target: &self.name,
            data_folder: location.data_folder(),
            config: (CONFIG, config),
        };
        packs::display_presets(&context, files, enabling, display)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        // A native install goes by its binary's name, the Flatpak by its app id, and an AppImage,
        // whose command name is `AppRun`, by the executable inside it, whatever it is called.
        installs::NATIVE_NAMES
            .into_iter()
            .flat_map(|name| {
                [
                    run_state(processes, Some(name), None),
                    runs_executable(processes, name),
                ]
            })
            .fold(
                run_state(processes, None, Some(installs::FLATPAK_ID)),
                worse,
            )
    }

    fn read_build(&self, path: &Path) -> Result<Build, AdapterError> {
        installs::read_build(path, self.runtime.as_ref())
    }

    fn main_config(&self) -> Option<&'static str> {
        Some(CONFIG)
    }

    fn new_config(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError> {
        let path = self.file_path(install, file)?;
        new_document(Format::Xml, file, path, EMPTY_CONFIG)
    }

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        // Read from Cemu's source, as its research records: it starts in a nested display and
        // closes on `WM_DELETE_WINDOW`, as SIGTERM exits without the save of its settings. It
        // asks to set itself up when `settings.xml` is missing, offers an update check
        // (`check_update` defaults to true) and starts from the user's MLC folder, which a probe
        // must not touch: an empty `mlc_path` is the default one beside the scratch data.
        self.location(install).ok_or(Unsupported {
            what: "probing an install that is gone",
        })?;
        Ok(ProbeRecipe::new(
            StartMode::NestedDisplay,
            CloseMethod::WmDeleteWindow,
            vec![
                (
                    NativeKey::new(CONFIG, Some("content"), "check_update"),
                    Value::Boolean(false),
                ),
                (
                    NativeKey::new(CONFIG, Some("content"), "mlc_path"),
                    Value::String(String::new()),
                ),
            ],
        ))
    }

    fn layout_systems(&self) -> &'static [&'static str] {
        LAYOUT_SYSTEMS
    }

    fn layout_needs_pad_id(&self) -> bool {
        true
    }

    /// The title id after `-t` (or `--title-id`) of the arguments, else the one a `.wiiu` file
    /// holds: a text file named after the game, which `-t` starts.
    fn launched_game(
        &self,
        rom: Option<&std::path::Path>,
        args: &[String],
    ) -> Result<Option<String>, AdapterError> {
        use crate::adapters::launched::{text_of, wiiu_title_id};
        let after_flag = args
            .windows(2)
            .find(|pair| matches!(pair[0].as_str(), "-t" | "--title-id"))
            .and_then(|pair| wiiu_title_id(&pair[1]));
        if after_flag.is_some() {
            return Ok(after_flag);
        }
        match rom {
            Some(path)
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("wiiu")) =>
            {
                Ok(wiiu_title_id(&text_of(path)?))
            }
            _ => Ok(None),
        }
    }

    /// It has no controller quit hotkey.
    fn has_quit_hotkey(&self) -> bool {
        false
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
        CemuAdapter::stage_layout_game(self, install, game, plan, files)
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Ok(IdRules {
            controller: ControllerIdForm::CemuUuid,
        })
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        // A graphic pack is a folder, which is staged with the files and not copied by itself.
        Err(Unsupported {
            what: "a single file as content",
        }
        .into())
    }
}
