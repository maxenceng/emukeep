use crate::adapters::version::{ShippedTable, TableError};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

mod error;
mod staged;

pub use error::AdapterError;
pub use staged::{GameFiles, GlobalFiles, Mirrored, OpenFile, Pins, RemovedLayout, Run, Unplugged};

use super::bindings::{BindingFix, Bindings, ControllerIdForm, PadFacts, StagedFile};
use super::codec::{self, Format};
use super::display::{PackPresets, ProfileEntries};
use super::flatpak::Deployment;
use super::process::ProcessList;
use super::sdl::SdlSource;
use super::version::{Version, VersionScheme, VersionTables};
use crate::display::Matched;
use crate::intent::{Content, Enabling, NativeEntry, NativeKey, Value};
use crate::layout::LayoutPlan;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InstallKind {
    Declared,
    AppImage,
    Flatpak,
    Native,
    Portable,
    Tarball,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartCommand {
    Program {
        program: PathBuf,
        args: Vec<String>,
    },
    Flatpak {
        app_id: String,
        deployment: Option<Deployment>,
    },
}

impl StartCommand {
    pub fn program(program: impl Into<PathBuf>) -> Self {
        Self::Program {
            program: program.into(),
            args: Vec::new(),
        }
    }

    pub fn flatpak(app_id: impl Into<String>, deployment: Option<Deployment>) -> Self {
        Self::Flatpak {
            app_id: app_id.into(),
            deployment,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub kind: InstallKind,
    pub version: Option<Version>,
    pub files: BTreeMap<String, PathBuf>,
    pub start: Option<StartCommand>,
}

impl Install {
    pub fn deployment(&self) -> Option<&Deployment> {
        match &self.start {
            Some(StartCommand::Flatpak { deployment, .. }) => deployment.as_ref(),
            _ => None,
        }
    }

    pub fn app_ref(&self) -> Option<String> {
        let (Some(StartCommand::Flatpak { app_id, .. }), Some(deployment)) =
            (&self.start, self.deployment())
        else {
            return None;
        };
        let deployed = deployment.deployed.as_ref()?;
        Some(format!(
            "app/{app_id}/{}/{}",
            deployed.arch, deployed.branch
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    NotRunning,
    Undeclared,
    CannotList,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherConfig {
    pub written: PathBuf,
    pub other: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported {
    pub what: &'static str,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is not supported for this target", self.what)
    }
}

impl std::error::Error for Unsupported {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StartMode {
    NestedDisplay,
    NoDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloseMethod {
    Sigterm,
    WmDeleteWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteMoment {
    OnClose,
    AtStart,
    MaybeAtStart,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProbeRecipe {
    pub start: StartMode,
    pub close: CloseMethod,
    pub writes: WriteMoment,
    pub seed: Vec<(NativeKey, Value)>,
    pub folders: Vec<PathBuf>,
    pub link: Vec<ProbeLink>,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeLink {
    pub from: PathBuf,
    pub to: PathBuf,
    pub generated: Vec<String>,
}

impl ProbeRecipe {
    pub fn new(start: StartMode, close: CloseMethod, seed: Vec<(NativeKey, Value)>) -> Self {
        Self {
            start,
            close,
            writes: WriteMoment::OnClose,
            seed,
            folders: Vec::new(),
            link: Vec::new(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_args(self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            args: args.into_iter().map(Into::into).collect(),
            ..self
        }
    }

    #[must_use]
    pub fn with_env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    #[must_use]
    pub fn writing(self, moment: WriteMoment) -> Self {
        Self {
            writes: moment,
            ..self
        }
    }

    #[must_use]
    pub fn creating(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folders.push(folder.into());
        self
    }

    #[must_use]
    pub fn linking(
        mut self,
        from: impl Into<PathBuf>,
        to: impl Into<PathBuf>,
        generated: &[&str],
    ) -> Self {
        self.link.push(ProbeLink {
            from: from.into(),
            to: to.into(),
            generated: generated.iter().map(|end| (*end).to_owned()).collect(),
        });
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct IdRules {
    pub controller: ControllerIdForm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSettings {
    None,
    One(&'static str),
    Several,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Earlier {
    Folder(Box<Path>),
    File(Option<Box<Path>>),
}

pub(super) fn read_file(target: &str, file: &str, path: &Path) -> Result<String, AdapterError> {
    std::fs::read_to_string(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            AdapterError::NotFound {
                target: target.to_owned(),
                file: file.to_owned(),
                path: path.to_owned(),
            }
        } else {
            AdapterError::Io {
                path: path.to_owned(),
                message: err.to_string(),
            }
        }
    })
}

pub(super) fn new_document(
    format: Format,
    file: &str,
    path: PathBuf,
    text: &str,
) -> Result<OpenFile, AdapterError> {
    Ok(OpenFile {
        path,
        original: String::new(),
        codec: codec::open(format, file, text)?,
    })
}

pub trait Adapter {
    fn target(&self) -> &str;

    fn version_scheme(&self) -> Option<VersionScheme> {
        self.shipped_table().map(|table| table.scheme)
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable>;

    fn version_tables(&self) -> Result<Option<&VersionTables>, TableError> {
        self.shipped_table().map(ShippedTable::tables).transpose()
    }

    fn installs(&self) -> Vec<Install>;

    fn can_probe(&self) -> bool {
        true
    }

    fn flatpak_app(&self) -> Option<&'static str>;

    fn launched(&self) -> Option<Install> {
        self.installs()
            .into_iter()
            .find(|install| install.start.is_some())
    }

    fn sdl_source(&self, _install: &Install) -> Result<Option<SdlSource>, TableError> {
        Ok(None)
    }

    fn other_config(&self, _install: &Install) -> Option<OtherConfig> {
        None
    }

    fn file_path(&self, install: &Install, file: &str) -> Result<PathBuf, AdapterError> {
        install
            .files
            .get(file)
            .cloned()
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.target().to_owned(),
                file: file.to_owned(),
            })
    }

    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError>;

    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported>;

    fn open_game(&self, _: &Install, _: &str, _: &str) -> Result<OpenFile, AdapterError> {
        Err(Unsupported {
            what: "per-game files",
        }
        .into())
    }

    fn game_settings(&self) -> GameSettings {
        GameSettings::None
    }

    fn per_game_files(&self, _install: &Install) -> Result<Option<super::PerGame>, AdapterError> {
        Ok(None)
    }

    fn stage_content(
        &self,
        _install: &Install,
        _game: &str,
        _files: &mut GameFiles,
        _source: &Path,
        _content: &Content,
        _run: &Run<'_>,
    ) -> Result<(), AdapterError> {
        Err(Unsupported {
            what: "per-game content",
        }
        .into())
    }

    fn stage_global_content(
        &self,
        _install: &Install,
        _files: &mut GlobalFiles,
        source: &Path,
        content: &Content,
    ) -> Result<(), AdapterError> {
        if let Content::Place(relative) = content {
            self.content_destination(source, relative)?;
        }
        Err(Unsupported {
            what: match content {
                Content::Place(_) => "a folder without a game",
                Content::Enable(_) => "enabling content without a game",
            },
        }
        .into())
    }

    fn check_run(&self, _install: &Install, _run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }

    fn check_entries(
        &self,
        _install: &Install,
        _entries: &[&NativeEntry],
    ) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }

    fn inherited(
        &self,
        _global: &[NativeEntry],
        _game: &str,
        _own: &[&NativeEntry],
    ) -> Result<Mirrored, AdapterError> {
        Ok(Mirrored::default())
    }

    fn mirror(&self, _entries: &[NativeEntry]) -> Result<Mirrored, AdapterError> {
        Ok(Mirrored::default())
    }

    fn display_entries(
        &self,
        _install: &Install,
        _display: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        Ok(ProfileEntries::default())
    }

    fn display_presets(
        &self,
        _install: &Install,
        _files: &GlobalFiles,
        _enabling: &Enabling,
        _display: &Matched,
    ) -> Result<PackPresets, AdapterError> {
        Ok(PackPresets::default())
    }

    fn layout_systems(&self) -> &'static [&'static str] {
        &[]
    }

    fn renders_hotkeys(&self) -> bool {
        false
    }

    fn layout_needs_pad_id(&self) -> bool {
        false
    }

    fn game_id_problem(&self, _id: &str) -> Option<String> {
        None
    }

    fn stage_layout(
        &self,
        _install: &Install,
        _plan: &LayoutPlan,
        _files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        Ok(())
    }

    fn stage_layout_game(
        &self,
        _install: &Install,
        _game: &str,
        _plan: &LayoutPlan,
        _files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        Ok(())
    }

    fn games_to_check_for_a_layout(&self, _install: &Install) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }

    fn stage_layout_removal(
        &self,
        _install: &Install,
        _game: &str,
        _files: &mut GameFiles,
    ) -> Result<Vec<RemovedLayout>, AdapterError> {
        Ok(Vec::new())
    }

    fn has_quit_hotkey(&self) -> bool {
        true
    }

    fn launched_game(
        &self,
        _rom: Option<&Path>,
        _args: &[String],
    ) -> Result<Option<String>, AdapterError> {
        Ok(None)
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState;

    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported>;

    fn main_config(&self) -> Option<&'static str> {
        None
    }

    fn first_run_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        self.probe_recipe(install).map_err(|_| Unsupported {
            what: "a first run",
        })
    }

    fn first_run_command(&self, install: &Install) -> Option<StartCommand> {
        install.start.clone()
    }

    fn new_config(&self, _install: &Install, _file: &str) -> Result<OpenFile, AdapterError> {
        Err(Unsupported {
            what: "seeding a new config",
        }
        .into())
    }

    fn read_build(&self, _path: &Path) -> Result<super::Build, AdapterError> {
        Err(Unsupported {
            what: "probing a build",
        }
        .into())
    }

    fn id_rules(&self, install: &Install) -> Result<IdRules, AdapterError>;

    fn bindings(&self, _install: &Install) -> Result<Bindings, Unsupported> {
        Err(Unsupported {
            what: "pad bindings",
        })
    }

    fn written_id(
        &self,
        install: &Install,
        pads: &[PadFacts],
        members: &[usize],
    ) -> Option<String> {
        let rules = self.id_rules(install).ok()?;
        super::bindings::written(rules.controller, pads, members)
    }

    fn stage_binding_fixes(
        &self,
        _install: &Install,
        _fixes: &[BindingFix],
    ) -> Result<Vec<StagedFile>, AdapterError> {
        Err(Unsupported {
            what: "pad bindings",
        }
        .into())
    }

    fn stages_placed_file(&self, _relative: &Path) -> bool {
        false
    }

    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError>;

    fn place_content(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let destination = self.content_destination(files, relative)?;
        super::content::copy_over(&files.join(relative), &destination)?;
        Ok(destination)
    }
}
