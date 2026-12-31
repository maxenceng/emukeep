//! The [`Adapter`] trait: what is known about one target and how to reach its files.

use crate::adapters::version::{ShippedTable, TableError};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

mod error;
mod staged;

pub use error::AdapterError;
pub use staged::{GameFiles, GlobalFiles, Mirrored, OpenFile, Pins, Run, Unplugged};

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

/// How a target is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InstallKind {
    /// Wherever the intent's `[paths]` says: a generic target has no install type of its own.
    Declared,
    AppImage,
    Flatpak,
    Native,
    Portable,
    /// An archive unpacked into a folder of the user's, such as the one EmuDeck unpacks.
    Tarball,
}

/// How an install is started, as the user's own would start it: never through EmuDeck's launchers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartCommand {
    /// A program and the arguments it always gets: an AppImage run directly, an unpacked
    /// emulator's executable, a binary of the system, or a generic target's declared command.
    Program { program: PathBuf, args: Vec<String> },
    /// `flatpak run <app_id>`, with where the app is deployed. `None` for a start built by hand,
    /// which is not read from an installation.
    Flatpak {
        app_id: String,
        deployment: Option<Deployment>,
    },
}

impl StartCommand {
    /// A program with no arguments of its own.
    pub fn program(program: impl Into<PathBuf>) -> Self {
        Self::Program {
            program: program.into(),
            args: Vec::new(),
        }
    }

    /// The Flatpak app `app_id`, deployed as `deployment` says.
    pub fn flatpak(app_id: impl Into<String>, deployment: Option<Deployment>) -> Self {
        Self::Flatpak {
            app_id: app_id.into(),
            deployment,
        }
    }
}

/// One install of a target found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub kind: InstallKind,
    /// `None` when the target has no version the adapter can read.
    pub version: Option<Version>,
    /// Logical file → the path it has in this install.
    pub files: BTreeMap<String, PathBuf>,
    /// How `launch` starts this install; `None` for one that is not started (a frontend's, or a
    /// generic target that names no command).
    pub start: Option<StartCommand>,
}

impl Install {
    /// Where the install is deployed, when it is a Flatpak read from an installation.
    pub fn deployment(&self) -> Option<&Deployment> {
        match &self.start {
            Some(StartCommand::Flatpak { deployment, .. }) => deployment.as_ref(),
            _ => None,
        }
    }

    /// The ref the install is deployed from (`app/<id>/<arch>/<branch>`), when it is a Flatpak
    /// whose active deployment leads to one.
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

/// Whether a target is running, which `apply` must know because most emulators rewrite their
/// config on exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    NotRunning,
    /// The target declares no process to look for. `apply` warns and goes on.
    Undeclared,
    /// A process is declared but the system would not list what runs, so whether it runs is
    /// not known. `apply` refuses the target unless it is told to go on with `--force`.
    CannotList,
}

/// A config that is there twice, in two data roots: the one emukeep writes, and the one the
/// emulator reads instead when it starts with a different `XDG_CONFIG_HOME` from emukeep's.
/// Which of the two the emulator reads is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherConfig {
    pub written: PathBuf,
    pub other: PathBuf,
}

/// A thing an adapter does not do, such as per-game files for a generic target.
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

/// How `check-update` gets a candidate build running on a scratch copy of the config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StartMode {
    /// The build needs a window: it runs in a nested, headless display.
    NestedDisplay,
    /// The build needs no display: its seed turns its video and audio off, and it runs in the
    /// probe's own session.
    NoDisplay,
}

/// How `check-update` makes a probed build save its config and exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloseMethod {
    /// SIGTERM to the emulator's own process, which closes it as the user would.
    Sigterm,
    /// A `WM_DELETE_WINDOW` message to the emulator's main window, over the nested display: the
    /// window is closed as its close button closes it. For an emulator that saves its config when
    /// its window closes and loses it to a signal (Cemu's handler exits without saving).
    WmDeleteWindow,
}

/// When a probed build writes its config, which says what the probe waits for before it closes the
/// build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteMoment {
    /// When it closes, as most do: the probe starts it, lets it settle, and closes it.
    OnClose,
    /// Always at its start, and not again until it closes (or never): the probe watches the config
    /// folder until the write, and then closes it.
    AtStart,
    /// At its start or not, which is not known beforehand: the run watches for the write, and a
    /// build still running when the watch ends is closed. A probe takes no write at all as nothing
    /// to migrate, so a probe recipe uses it only for a build that writes at its start just to
    /// migrate its config. A first run is judged after the close, as a generic target may write
    /// only then.
    MaybeAtStart,
}

/// How `check-update` starts, closes and pre-seeds a target. The other adapters fill it in with
/// their own.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProbeRecipe {
    pub start: StartMode,
    pub close: CloseMethod,
    /// When the build writes its config.
    pub writes: WriteMoment,
    /// Keys to write in the scratch config before the start, so a first-run prompt does not wait
    /// for an answer.
    pub seed: Vec<(NativeKey, Value)>,
    /// Folders the probe makes in the scratch before the start, each by the absolute path this
    /// install has it at: a config folder, so a target that asks about importing from another
    /// emulator when it is missing does not ask (Eden), or a data folder, so a target that offers
    /// to migrate another emulator's data when its own is missing (Azahar's, from Citra or
    /// Lime3DS) does not offer.
    pub folders: Vec<PathBuf>,
    /// Folders of the user's that the probe links into the scratch data folder: what the target
    /// asks for on every start without them, such as keys.
    pub link: Vec<ProbeLink>,
    /// Arguments the build is started with, after its own command: a build that needs one to load
    /// its config and save it without opening a window. Empty for a target that starts bare.
    pub args: Vec<String>,
    /// Environment the build is started with besides the probe's own, by name and value.
    pub env: Vec<(String, String)>,
}

/// A folder of the user's whose files a probe links into its scratch data folder rather than
/// copying, so the user's own files (Eden's keys) are never duplicated. The folder in the scratch
/// is the scratch's own, holding a link to each of the user's files: a file the build makes there
/// stays in the scratch, where a link to the whole folder would have taken it into the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeLink {
    /// The user's folder, absolute, as the install being probed reads it. It may not exist: the
    /// probe then links nothing and the target asks as it would.
    pub from: PathBuf,
    /// Where the link goes, by path under the scratch data folder.
    pub to: PathBuf,
    /// How the names of the files the build writes there itself end; those of the user's are not
    /// linked, so the build writes its own in the scratch instead of through a link into theirs
    /// (Eden works out `title.keys_autogenerated` again on every start).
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

    /// The same recipe, starting the build with `args`.
    #[must_use]
    pub fn with_args(self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            args: args.into_iter().map(Into::into).collect(),
            ..self
        }
    }

    /// The same recipe, starting the build with the environment variable `name` set to `value`.
    #[must_use]
    pub fn with_env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    /// The same recipe, for a build that writes its config at `moment`.
    #[must_use]
    pub fn writing(self, moment: WriteMoment) -> Self {
        Self {
            writes: moment,
            ..self
        }
    }

    /// The same recipe, making the folder `folder` of the install in the scratch before the start.
    #[must_use]
    pub fn creating(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folders.push(folder.into());
        self
    }

    /// The same recipe, linking the user's folder `from` as `to` under the scratch data folder.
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

/// How one install of a target writes controller and game ids. Where that changes with the
/// version, the adapter builds it from the [`IdForm`](super::version::IdForm)s of its version
/// tables that hold the install's version. Its fields arrive with the adapters that have them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct IdRules {
    /// How the install writes a controller's id.
    pub controller: ControllerIdForm,
}

/// Which logical files a target keeps one game's settings in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSettings {
    /// The target has no per-game files.
    None,
    /// One file, this one when the intent names none, as for a game with only content to place.
    /// Entries in two are refused.
    One(&'static str),
    /// As many as the intent names, each opened by [`Adapter::open_game`] and staged together,
    /// all saved or none. A game with no entries opens none.
    Several,
}

/// What a content placement clashes with: what the same run placed at the destination first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Earlier {
    /// The folder of `files/` placed there.
    Folder(Box<Path>),
    /// The file of `files/` placed there, when it is known.
    File(Option<Box<Path>>),
}

/// Reads logical file `file` of `target` from `path`; a file that is not there is
/// [`AdapterError::NotFound`].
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

/// The document `text` to be saved as `file`, which is not there yet.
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

/// Everything known about one target.
///
/// There is one implementation per target. An adapter that cannot do something says so with
/// [`Unsupported`], so a caller learns what is missing instead of getting a quiet default.
pub trait Adapter {
    /// The target's name, as the intent names it.
    fn target(&self) -> &str;

    /// How this adapter's version strings parse and compare; `None` for a target with no version.
    /// It is the [`scheme`](super::version::ShippedTable::scheme) of the shipped table, so the
    /// two cannot disagree; only a target with a version and no tables overrides it.
    fn version_scheme(&self) -> Option<VersionScheme> {
        self.shipped_table().map(|table| table.scheme)
    }

    /// The version table the target's entries are translated with; `None` when they are written as
    /// they are, even if a table is shipped for something else (Cemu's SDL, what RPCS3 boots).
    fn shipped_table(&self) -> Option<&'static ShippedTable>;

    /// What is known of the target's enums, key renames and id forms per version, from
    /// [`shipped_table`](Self::shipped_table).
    fn version_tables(&self) -> Result<Option<&VersionTables>, TableError> {
        self.shipped_table().map(ShippedTable::tables).transpose()
    }

    /// The installs found on this machine.
    fn installs(&self) -> Vec<Install>;

    /// Whether a new build of the target can be tested before it replaces the one in use:
    /// [`probe_recipe`](Self::probe_recipe) has an answer for it. `doctor` asks for the tools of
    /// `check-update` and `update` only for a target that does.
    fn can_probe(&self) -> bool {
        true
    }

    /// The id of the target's Flatpak app; `None` only for a target whose builds cannot be probed.
    /// It has no default: one left out would let an update no probe has seen through.
    fn flatpak_app(&self) -> Option<&'static str>;

    /// The install `launch` starts, and so the one an update follows: the first that has a way to
    /// be started, in the order of [`installs`](Self::installs): Ryubing's tarball, an AppImage, a
    /// Flatpak, then a native one.
    fn launched(&self) -> Option<Install> {
        self.installs()
            .into_iter()
            .find(|install| install.start.is_some())
    }

    /// The SDL `install` reads input through: the major version, the hints it sets, and the copy of
    /// libSDL3 it ships, which `pads` enumerates the connected pads with. `None` for a target that
    /// reads no input through SDL: a frontend, a generic target, or RetroArch on a joypad driver
    /// that is not SDL's (`udev`, its default on Linux).
    fn sdl_source(&self, _install: &Install) -> Result<Option<SdlSource>, TableError> {
        Ok(None)
    }

    /// A second config the emulator may read instead of the one `install` has, when one exists:
    /// the one in the data root a different `XDG_CONFIG_HOME` gives it, as [`OtherConfig`] says.
    fn other_config(&self, _install: &Install) -> Option<OtherConfig> {
        None
    }

    /// Where logical file `file` of `install` is, or why that cannot be said; by default the one
    /// [`Install::files`] holds. A target whose logical files are named after what is on disk,
    /// such as one per core, overrides it, and `apply` and `doctor` ask it and not the map.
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

    /// Reads logical file `file` of `install` and opens it with its codec. A file that is not there
    /// is an error, unless the target reads one that emukeep makes: that one opens, and is created
    /// when saved.
    fn open(&self, install: &Install, file: &str) -> Result<OpenFile, AdapterError>;

    /// Where `file` lives for one game, by its native id.
    fn game_file(&self, install: &Install, game: &str, file: &str) -> Result<PathBuf, Unsupported>;

    /// Opens `file` of one game, by its native id, with its codec. A game's file
    /// that does not exist yet is created when saved. It opens empty, or as a copy of the file the
    /// emulator reads for the game until then, when the new one replaces that file whole.
    fn open_game(&self, _: &Install, _: &str, _: &str) -> Result<OpenFile, AdapterError> {
        Err(Unsupported {
            what: "per-game files",
        }
        .into())
    }

    /// Which logical files a game's settings are in. [`GameSettings::None`] by default.
    fn game_settings(&self) -> GameSettings {
        GameSettings::None
    }

    /// The per-game files `install` holds, opened and read for `prune`: for each, the keys it holds
    /// with what the emulator reads without them, the controller profiles it names, or, for a file
    /// the emulator reads whole instead of the one below, whether it equals that one. `None` for a
    /// target with no per-game files. A file that cannot be read is left alone with a warning,
    /// and a config the layers below are read from that cannot be read is an error naming it,
    /// since nothing is then known of what a key would read as.
    fn per_game_files(&self, _install: &Install) -> Result<Option<super::PerGame>, AdapterError> {
        Ok(None)
    }

    /// Puts `content` into the files of one game, in memory: places a code or a patch the game
    /// lacks, or turns one on by name. A target that keeps content in the game's settings edits
    /// [`GameFiles::settings`]; one whose content is a file of its own adds it to
    /// [`GameFiles::beside`]. Nothing is written: saving `files` is the caller's. `source` is the
    /// intent's `files/`. Enabling sees what was staged before it and nothing later, so a caller
    /// places a game's content before it enables any.
    ///
    /// `run` is what the run staged before this game: the target's own files first, then the
    /// games before it. A rule that reads a value of the target's own config reads it there.
    ///
    /// Content scoped to a game comes here; global content goes to [`Adapter::place_content`].
    /// The scope routes it, so a caller never tries one and falls back to the other.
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

    /// Puts content that no game owns into the target's files, in memory: places a folder from
    /// `source` (the intent's `files/`) or turns something on by name, with its presets. Nothing
    /// is written: saving [`GlobalFiles`] is the caller's. A caller stages a run's folders before
    /// it stages any name to turn on, so a name may be in a folder placed in the same run.
    ///
    /// Content scoped to a game goes to [`Adapter::stage_content`], and a single file to
    /// [`Adapter::place_content`]: the scope and what is placed route it, so a caller never tries
    /// one and falls back to another.
    ///
    /// By default the folder is refused for the reason [`Adapter::content_destination`] gives.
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

    /// Judges the run as a whole, which a rule on one file cannot: refuses one whose files, taken
    /// together, would not do what they say, and returns what it goes on despite, for a person to
    /// read. Called once everything is staged and before anything is saved, so a rule that depends
    /// on what one game's file holds for another game is checked here, where the order games were
    /// staged in does not matter. Nothing to check by default.
    fn check_run(&self, _install: &Install, _run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }

    /// Judges the entries one install is given, before anything is staged: the intent's global and
    /// per-game native entries for the target, as written, which a rule that depends on the
    /// install's version or on what its files hold cannot judge from one file at a time. Refuses
    /// what the install could not read, and returns what it goes on despite, for a person to
    /// read. `apply` refuses with it and `doctor` reports it, so the two say it the same way.
    /// Nothing to check by default.
    fn check_entries(
        &self,
        _install: &Install,
        _entries: &[&NativeEntry],
    ) -> Result<Vec<String>, AdapterError> {
        Ok(Vec::new())
    }

    /// The entries game `game`'s files take from the target's global `entries`, besides its own
    /// `own`: for a target that reads a game's file instead of the wider file, so a value the
    /// intent sets for all must be in the game's file too. They are scoped to the game and come
    /// before the game's own, which win. Nothing by default.
    fn inherited(
        &self,
        _global: &[NativeEntry],
        _game: &str,
        _own: &[&NativeEntry],
    ) -> Result<Mirrored, AdapterError> {
        Ok(Mirrored::default())
    }

    /// The entries `entries` need written besides themselves, for a target that keeps a value in two
    /// files: the settings of an app, and a copy of some of them its scripts read. The caller
    /// writes both in one save and puts both back when it fails. An entry on a copy that the
    /// intent also sets on the original is refused, as is any two inputs for one destination.
    /// Nothing by default.
    fn mirror(&self, _entries: &[NativeEntry]) -> Result<Mirrored, AdapterError> {
        Ok(Mirrored::default())
    }

    /// The native entries the matched display profile writes in `install`: the render target as the
    /// install's own resolution, the aspect and, for a Switch emulator, the docked flag, each in
    /// the words of the install's version (an enum by name, which the version tables translate).
    /// A profile that asks for nothing the target has, or a target that has no display setting,
    /// gives none; what could not be written, or was written less than asked, is a warning.
    /// Nothing is written: the caller stages the entries with the global ones.
    fn display_entries(
        &self,
        _install: &Install,
        _display: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        Ok(ProfileEntries::default())
    }

    /// The presets the matched display profile chooses in the graphic pack `enabling` names, for a
    /// target that chooses a resolution by the preset of a pack (Cemu). `files` is what the run
    /// staged, which may hold the pack. A pack with no resolution presets gets none and no
    /// warning; one with none for the size is named in a warning. The caller keeps the presets
    /// the intent names itself beside these. None by default.
    fn display_presets(
        &self,
        _install: &Install,
        _files: &GlobalFiles,
        _enabling: &Enabling,
        _display: &Matched,
    ) -> Result<PackPresets, AdapterError> {
        Ok(PackPresets::default())
    }

    /// The systems whose layouts the target renders, by the names the intent gives them. None
    /// for a target that takes no layout.
    fn layout_systems(&self) -> &'static [&'static str] {
        &[]
    }

    /// Whether the target has controller hotkeys the hotkey set is written to.
    fn renders_hotkeys(&self) -> bool {
        false
    }

    /// Whether the layout needs the id of a connected pad, which no pad listed cannot give: the
    /// target's layout is then skipped with a warning. A target that binds by position
    /// (PCSX2, DuckStation, RetroArch) needs none.
    fn layout_needs_pad_id(&self) -> bool {
        false
    }

    /// Why `id` is not a native game id of the target, when it is not. A layout of a system two
    /// targets render may name a game of the other one, which this target leaves alone.
    fn game_id_problem(&self, _id: &str) -> Option<String> {
        None
    }

    /// Puts the layouts of `plan` for the target's systems and its hotkeys into the files of
    /// `install`, in memory: each player's bindings, with the keyboard and mouse bindings of the
    /// players written removed unless the layout keeps them, and the profile files that games with
    /// a layout of their own select. A file the entries staged is edited here, and one the run has
    /// not staged yet is opened. Nothing is written: saving is the caller's. Nothing by default.
    ///
    /// A player the layout writes is plugged in. One no pad fills ([`LayoutPlan::absent`]) is
    /// unplugged when the target would still give a game a controller for them and they are set to
    /// a pad alone, and is then named in [`GlobalFiles::unplugged`]; any other is left as it is. A native entry on
    /// where a player is plugged in ([`GlobalFiles::pins`]) wins: that player is neither plugged in
    /// nor unplugged.
    fn stage_layout(
        &self,
        _install: &Install,
        _plan: &LayoutPlan,
        _files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        Ok(())
    }

    /// Makes game `game`'s settings file select the profile [`Adapter::stage_layout`] wrote for
    /// its layout, for a game whose layout differs from the system's. A player is plugged in and
    /// unplugged in the game's own files as in [`Adapter::stage_layout`], where those say it.
    /// Nothing by default.
    fn stage_layout_game(
        &self,
        _install: &Install,
        _game: &str,
        _plan: &LayoutPlan,
        _files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        Ok(())
    }

    /// Whether the emulator has a controller hotkey to quit with. `true` by default; one without
    /// it is closed by `launch`'s quit combo.
    fn has_quit_hotkey(&self) -> bool {
        true
    }

    /// The native id of the game a launch starts, when it can be read cheaply from the ROM's file
    /// or from the arguments the emulator is given (a title id in either, a disc's header): `None`
    /// when the target has no such reader or the ROM names no game. `Err` is a ROM that could not
    /// be read, which is not the same as one that names none.
    fn launched_game(
        &self,
        _rom: Option<&Path>,
        _args: &[String],
    ) -> Result<Option<String>, AdapterError> {
        Ok(None)
    }

    /// Whether the target runs now.
    fn is_running(&self, processes: &dyn ProcessList) -> RunState;

    /// How `check-update` probes the target, for the user's `install`: a folder the recipe links
    /// is where that install keeps it, as the Flatpak's differs from the host's.
    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported>;

    /// The logical file that holds the target's settings: while it is missing the target has never
    /// been run, and `apply` starts it once before writing it. `None` for a target that names no
    /// such file, where every file the intent writes is looked at.
    fn main_config(&self) -> Option<&'static str> {
        None
    }

    /// How `apply` starts, closes and pre-seeds an installed target that has no config yet: as it
    /// is probed, but for a target whose seeds would keep it from writing its own defaults.
    fn first_run_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported> {
        self.probe_recipe(install).map_err(|_| Unsupported {
            what: "a first run",
        })
    }

    /// What a first run of `install` starts.
    fn first_run_command(&self, install: &Install) -> Option<StartCommand> {
        install.start.clone()
    }

    /// An empty document to be saved as `file`, for the keys a first run seeds before the target
    /// has written the file.
    fn new_config(&self, _install: &Install, _file: &str) -> Result<OpenFile, AdapterError> {
        Err(Unsupported {
            what: "seeding a new config",
        }
        .into())
    }

    /// The build at `path`, which is not an install of the user's: an AppImage, a folder, or a
    /// Flatpak app folder, with its version read the way an install's is. What `check-update`
    /// probes. Refused when `path` is no build of this target's.
    fn read_build(&self, _path: &Path) -> Result<super::Build, AdapterError> {
        Err(Unsupported {
            what: "probing a build",
        }
        .into())
    }

    /// How `install` writes controller and game ids.
    fn id_rules(&self, install: &Install) -> Result<IdRules, AdapterError>;

    /// The pad ids `install`'s configs hold: each active controller's and each saved profile's,
    /// with the file, the place in it and the player slot, which `pads` judges against the
    /// connected pads. A file that is there and cannot be read is listed apart, never as no
    /// binding. Nothing is written.
    fn bindings(&self, _install: &Install) -> Result<Bindings, Unsupported> {
        Err(Unsupported {
            what: "pad bindings",
        })
    }

    /// The id `install` writes for the connected pads at `members` (indexes into `pads`, which
    /// lists every connected pad in the order SDL listed them), in the form its version writes;
    /// `None` when it writes none for them: the install binds one pad where `members` are
    /// several, it does not write ids, or its [`id_rules`](Self::id_rules) cannot be told.
    fn written_id(
        &self,
        install: &Install,
        pads: &[PadFacts],
        members: &[usize],
    ) -> Option<String> {
        let rules = self.id_rules(install).ok()?;
        super::bindings::written(rules.controller, pads, members)
    }

    /// The files of `install` with each of `fixes` rewritten, in memory, from the bytes the
    /// files hold now; every other byte is kept. A binding that is no longer in its file as it
    /// was listed refuses the lot. Nothing is written: saving is the caller's.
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

    /// Whether the file `relative` of `files/`, when global content places it, is staged in memory
    /// by [`Adapter::stage_global_content`] and saved with the run's files, and not copied once
    /// they are saved. A target that keeps something beside the files it places (shadPS4's patch
    /// index), or whose rules read a file the run places (RPCS3's patch files), stages them. No
    /// file is by default.
    fn stages_placed_file(&self, _relative: &Path) -> bool {
        false
    }

    /// Where `place_content` puts `relative`, a path under `files` (the intent's `files/`), once
    /// it has checked what placing checks: that the target takes content without a game, that
    /// `relative` is a file inside `files`. Nothing is written, so a caller can say what it would
    /// place and refuse what placing would refuse before it writes anything. This is global
    /// content; content scoped to a game goes to [`Adapter::stage_content`].
    fn content_destination(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError>;

    /// Copies `relative` to its [`content_destination`](Adapter::content_destination), making the
    /// folders, and replaces a copy that is there. Returns the copy's path. A symlink at the
    /// destination is replaced by the file, so what it points at is never written.
    fn place_content(&self, files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
        let destination = self.content_destination(files, relative)?;
        super::content::copy_over(&files.join(relative), &destination)?;
        Ok(destination)
    }
}
