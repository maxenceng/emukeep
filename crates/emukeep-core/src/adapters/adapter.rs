//! The [`Adapter`] trait: what is known about one target and how to reach its files.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use super::bindings::{BindingFix, Bindings, ControllerIdForm, PadFacts, StagedFile};
use super::codec::{Codec, CodecError};
use super::content::PlacedFolder;
use super::display::{Displayed, PackPresets};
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

/// One install of a target found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub kind: InstallKind,
    /// `None` when the target has no version the adapter can read.
    pub version: Option<Version>,
    /// Logical file → the path it has in this install.
    pub files: BTreeMap<String, PathBuf>,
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

/// How `check-update` starts, closes and pre-seeds a target. The other adapters fill it in with
/// their own.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProbeRecipe {
    pub start: StartMode,
    pub close: CloseMethod,
    /// Keys to write in the scratch config before the start, so a first-run prompt does not wait
    /// for an answer.
    pub seed: Vec<(NativeKey, Value)>,
    /// Whether the scratch config folder is made before the start, so a target that asks about
    /// importing from another emulator when its config folder is missing does not ask.
    pub create_config_folder: bool,
    /// Whether the scratch data folder is made before the start, so a target that offers to
    /// migrate another emulator's data when its own folder is missing (Azahar's, from Citra or
    /// Lime3DS) does not offer.
    pub create_data_folder: bool,
    /// Folders of the user's that the probe links into the scratch data folder: what the target
    /// asks for on every start without them, such as keys.
    pub link: Vec<ProbeLink>,
    /// Arguments the build is started with, after its own command: a build that needs one to load
    /// its config and save it without opening a window. Empty for a target that starts bare.
    pub args: Vec<String>,
    /// Environment the build is started with besides the probe's own, by name and value.
    pub env: Vec<(String, String)>,
}

/// A folder of the user's that a probe links into its scratch data folder rather than copying,
/// so the user's own files (Eden's keys) are never duplicated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeLink {
    /// The user's folder, absolute, as the install being probed reads it. It may not exist: the
    /// probe then links nothing and the target asks as it would.
    pub from: PathBuf,
    /// Where the link goes, by path under the scratch data folder.
    pub to: PathBuf,
}

impl ProbeRecipe {
    pub fn new(start: StartMode, close: CloseMethod, seed: Vec<(NativeKey, Value)>) -> Self {
        Self {
            start,
            close,
            seed,
            create_config_folder: false,
            create_data_folder: false,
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

    /// The same recipe, making the scratch config folder before the start.
    #[must_use]
    pub fn creating_config_folder(self) -> Self {
        Self {
            create_config_folder: true,
            ..self
        }
    }

    /// The same recipe, making the scratch data folder before the start.
    #[must_use]
    pub fn creating_data_folder(self) -> Self {
        Self {
            create_data_folder: true,
            ..self
        }
    }

    /// The same recipe, linking the user's folder `from` as `to` under the scratch data folder.
    #[must_use]
    pub fn linking(mut self, from: impl Into<PathBuf>, to: impl Into<PathBuf>) -> Self {
        self.link.push(ProbeLink {
            from: from.into(),
            to: to.into(),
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

/// Why an adapter could not reach or edit a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    /// The target has no logical file of this name.
    UnknownFile {
        target: String,
        file: String,
    },
    /// The file is declared but is not there. Nothing is created in its place.
    NotFound {
        target: String,
        file: String,
        path: PathBuf,
    },
    /// The file is there but could not be read or written.
    Io {
        path: PathBuf,
        message: String,
    },
    /// The file's codec refused it or an edit.
    Codec(CodecError),
    /// The target has no install to edit.
    NoInstall {
        target: String,
    },
    /// A code, patch or graphic pack to enable is not among those the target knows for the game.
    ContentNotFound {
        target: String,
        game: String,
        name: String,
    },
    /// Content to enable is not among the game's files, and what the target ships, which may
    /// hold it, could not be read from `path`.
    ShippedContentUnreadable {
        target: String,
        game: String,
        name: String,
        path: PathBuf,
        message: String,
    },
    /// The content file `source` belongs at `destination`, where the same run already places a
    /// different one.
    ContentConflict {
        target: String,
        game: String,
        source: PathBuf,
        /// What was placed there first.
        with: Box<Earlier>,
        destination: PathBuf,
    },
    /// The game is a later disc of a set, and the target keeps a set's settings in its first
    /// disc's file: a setting for this disc would be written where the target does not look.
    LaterDisc {
        target: String,
        game: String,
        first: String,
    },
    /// The target's list of disc sets could not be read from `path`, so whether `game` is a later
    /// disc is not known.
    DiscSetsUnreadable {
        target: String,
        game: String,
        path: PathBuf,
        message: String,
    },
    /// The intent sets `key`, whose value the target copies into `twin`, and sets `twin` too: two
    /// inputs for one destination, of which one would silently win.
    MirrorConflict {
        target: String,
        /// The keys as the intent names them, as text.
        key: String,
        twin: String,
    },
    /// Logical file `file` of `target` is refused, for the reason given.
    FileRefused {
        target: String,
        file: String,
        reason: String,
    },
    /// Content `name` of `target` cannot be placed or turned on, for the reason given.
    ContentRefused {
        target: String,
        name: String,
        reason: String,
    },
    Unsupported(Unsupported),
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFile { target, file } => {
                write!(f, "`{file}` is not a file of `{target}`")
            }
            Self::NotFound { target, file, path } => write!(
                f,
                "`{file}` of `{target}` was not found at {}",
                path.display()
            ),
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Codec(err) => err.fmt(f),
            Self::NoInstall { target } => write!(f, "no install of `{target}` was found"),
            Self::ContentNotFound { target, game, name } => write!(
                f,
                "`{name}` is not content `{target}` knows for game `{game}`: place it from files/ or name one the game has"
            ),
            Self::ShippedContentUnreadable {
                target,
                game,
                name,
                path,
                message,
            } => write!(
                f,
                "`{name}` is not in the files of game `{game}`, and what `{target}` ships could not be read from {}: {message}",
                path.display()
            ),
            Self::ContentConflict {
                target,
                game,
                source,
                with,
                destination,
            } => match &**with {
                Earlier::Folder(known) => write!(
                    f,
                    "{} cannot be placed for game `{game}` of `{target}`: {} is already placed at {}, which holds one folder; merge them into one",
                    source.display(),
                    known.display(),
                    destination.display()
                ),
                Earlier::File(first) => {
                    write!(
                        f,
                        "{} cannot be placed for game `{game}` of `{target}`: another content file is already placed at {}",
                        source.display(),
                        destination.display()
                    )?;
                    if let Some(first) = first {
                        write!(f, " ({})", first.display())?;
                    }
                    write!(f, ", which holds one file; merge them into one")
                }
            },
            Self::LaterDisc {
                target,
                game,
                first,
            } => write!(
                f,
                "`{game}` is a later disc of a set: `{target}` keeps the settings of the set in the file of its first disc, `{first}`; put the entry on `{first}`, or set `[Main] UseSeparateConfigForDiscSet = true` on `{first}` to give `{game}` a file of its own"
            ),
            Self::DiscSetsUnreadable {
                target,
                game,
                path,
                message,
            } => write!(
                f,
                "whether `{game}` is a later disc of a set of `{target}` is not known, as its disc sets could not be read from {}: {message}",
                path.display()
            ),
            Self::MirrorConflict { target, key, twin } => write!(
                f,
                "{key} of `{target}` is also written to {twin}, which the intent sets too: set only {key}"
            ),
            Self::FileRefused {
                target,
                file,
                reason,
            } => write!(f, "`{file}` of `{target}`: {reason}"),
            Self::ContentRefused {
                target,
                name,
                reason,
            } => write!(f, "`{name}` of `{target}`: {reason}"),
            Self::Unsupported(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for AdapterError {}

impl From<CodecError> for AdapterError {
    fn from(err: CodecError) -> Self {
        Self::Codec(err)
    }
}

impl From<Unsupported> for AdapterError {
    fn from(err: Unsupported) -> Self {
        Self::Unsupported(err)
    }
}

/// What a write of some entries also needs, as [`Adapter::mirror`] says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mirrored {
    /// The entries to write besides the ones asked for: the copy of each into the file the target's
    /// own scripts read.
    pub entries: Vec<NativeEntry>,
    /// What the run goes on despite, for a person to read: an entry that has no copy.
    pub warnings: Vec<String>,
}

/// A logical file read from disk and opened with its codec.
pub struct OpenFile {
    pub path: PathBuf,
    /// The file as it was read, to tell whether an edit changed anything.
    pub original: String,
    pub codec: Box<dyn Codec>,
}

impl OpenFile {
    /// Whether the codec's file differs from the one that was read.
    pub fn changed(&self) -> bool {
        self.codec.render() != self.original
    }
}

/// A game's own settings files together with the files staged beside them, such as PCSX2's
/// `.pnach` patches, which are files of their own and not a part of the settings. All of them are
/// in memory: saving is the caller's, and a caller that saves only on success never writes part
/// of a game.
pub struct GameFiles {
    /// The game's settings files, as [`Adapter::open_game`] opened them, in the order the intent
    /// names them. A target keeps one (see [`Adapter::game_settings`]), which
    /// [`GameFiles::settings_file`] gives; one that keeps a game's settings in several, such as
    /// a RetroArch core's options and its overrides, has each here. A game with only content to
    /// place, such as a later disc of a DuckStation set, may hold its file unchanged: placing
    /// never edits it, so it is never saved, and [`Adapter::check_run`] judges only one that
    /// changes. A target whose content never edits settings may hold none for such a game.
    pub settings: Vec<OpenFile>,
    /// The files content was staged into beside `settings`: new ones, and existing ones whose
    /// bytes change. Staging later content sees them, so a patch placed in a run can be enabled
    /// in the same run.
    pub beside: Vec<OpenFile>,
    /// The file of `files/` each file of `beside` was staged from, by its destination, so a
    /// second, different file for one destination is refused naming both.
    pub sources: Vec<(PathBuf, PathBuf)>,
    /// The folders of `files/` staged to be placed whole, such as an Eden mod. A folder that
    /// already holds what `files/` holds is not staged. Staging later content sees them, so a
    /// mod placed in a run can be enabled in the same run.
    pub folders: Vec<PlacedFolder>,
    /// The folders of `files/` the destination holds already, so nothing is placed: kept so that
    /// a different folder staged for the same destination is a conflict, not a replacement of
    /// what the first one stands for.
    pub held: Vec<PlacedFolder>,
    /// What was found and the run goes on despite, for a person to read: content placed that the
    /// target will not use as things stand, such as a texture pack with custom textures off.
    pub warnings: Vec<String>,
}

impl GameFiles {
    /// A game with one settings file and nothing staged beside it.
    pub fn new(settings: OpenFile) -> Self {
        Self::of(vec![settings])
    }

    /// A game with these settings files, possibly none, and nothing staged beside them.
    pub fn of(settings: Vec<OpenFile>) -> Self {
        Self {
            settings,
            beside: Vec::new(),
            sources: Vec::new(),
            folders: Vec::new(),
            held: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// The game's one settings file, for a target whose games have exactly one: every target but
    /// one that keeps a game's settings in several files.
    ///
    /// # Panics
    ///
    /// When the game has none or several: the adapter built it with [`GameFiles::new`].
    pub fn settings_file(&self) -> &OpenFile {
        match self.settings.as_slice() {
            [file] => file,
            other => panic!(
                "a game of this target has one settings file, not {}",
                other.len()
            ),
        }
    }

    /// [`GameFiles::settings_file`], to edit.
    ///
    /// # Panics
    ///
    /// As [`GameFiles::settings_file`] does.
    pub fn settings_file_mut(&mut self) -> &mut OpenFile {
        let count = self.settings.len();
        match self.settings.as_mut_slice() {
            [file] => file,
            _ => panic!("a game of this target has one settings file, not {count}"),
        }
    }

    /// The files whose bytes changed, the settings files first: the ones to save.
    pub fn changed(&self) -> impl Iterator<Item = &OpenFile> {
        self.settings
            .iter()
            .chain(&self.beside)
            .filter(|file| file.changed())
    }
}

/// What `apply` has staged of a target's own files while it turns on and places content that no
/// game owns, such as a Cemu graphic pack. All of it is in memory: saving is the caller's, and a
/// caller that saves only on success never writes part of it.
pub struct GlobalFiles {
    /// The target's own files the run changes, as [`stage_entries`](super::stage_entries) staged
    /// them. A file the content changes is edited here, or added when it is not here yet, so a
    /// file the entries also write is edited once and not twice.
    pub own: Vec<OpenFile>,
    /// The folders of `files/` staged to be placed whole, such as a graphic pack. A folder that
    /// already holds what `files/` holds is not staged. Staging later content sees them, so a
    /// pack placed in a run can be enabled in the same run.
    pub folders: Vec<PlacedFolder>,
    /// The folders of `files/` the destination holds already, so nothing is placed, as in
    /// [`GameFiles::held`].
    pub held: Vec<PlacedFolder>,
    /// What the run has turned on so far, to refuse the same thing turned on twice differently.
    /// Each is named by what the adapter resolved it to, not as the intent spells it: do not
    /// compare it with a name of the intent.
    pub enabled: Vec<Enabling>,
    /// What was found and the run goes on despite, for a person to read.
    pub warnings: Vec<String>,
}

impl GlobalFiles {
    /// Nothing staged beyond the target's own files `own`.
    pub fn new(own: Vec<OpenFile>) -> Self {
        Self {
            own,
            folders: Vec::new(),
            held: Vec::new(),
            enabled: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

/// What one run of `apply` has staged for an install so far, in memory: the target's own files
/// and the files of each game staged before, changed or not. A rule that depends on a value in a
/// config reads it here first and on disk only when the run does not stage that file, so a run is
/// judged by what it is about to write and not by what the previous run left.
#[derive(Clone, Copy)]
pub struct Run<'a> {
    /// The target's global entries as this install is given them, whether or not they change a
    /// file: `own` holds only the files that change, so a rule on what the intent asks for is
    /// judged from these.
    pub entries: &'a [NativeEntry],
    /// The target's own files, as [`stage_entries`](super::stage_entries) staged them.
    pub own: &'a [OpenFile],
    /// Each game staged so far, by native id.
    pub games: &'a [(String, GameFiles)],
}

impl<'a> Run<'a> {
    /// A run that stages nothing yet, so every config is read from disk.
    pub fn empty() -> Self {
        Self {
            entries: &[],
            own: &[],
            games: &[],
        }
    }

    /// The text the run leaves at `path`, when it stages that file. A file staged more than once,
    /// such as a config a game edits beside its own file, is saved in staging order, so the copy
    /// staged last is the one left: each game's copy starts from the one before it.
    pub fn staged(&self, path: &Path) -> Option<&'a str> {
        self.own
            .iter()
            .chain(
                self.games
                    .iter()
                    .flat_map(|(_, files)| files.settings.iter().chain(&files.beside)),
            )
            .rfind(|file| file.path == path)
            .map(|file| file.codec.render())
    }

    /// The text at `path` once the run is saved: the staged one, else the one on disk; a file
    /// that cannot be read is empty.
    pub fn text(&self, path: &Path) -> String {
        self.staged(path).map_or_else(
            || {
                std::fs::read(path)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default()
            },
            str::to_owned,
        )
    }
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

/// Everything known about one target.
///
/// There is one implementation per target. An adapter that cannot do something says so with
/// [`Unsupported`], so a caller learns what is missing instead of getting a quiet default.
pub trait Adapter {
    /// The target's name, as the intent names it.
    fn target(&self) -> &str;

    /// How this adapter's version strings parse and compare; `None` for a target with no version.
    /// It is the [`scheme`](super::version::VersionTables::scheme) of the version tables, so the
    /// two cannot disagree; only a target with a version and no tables overrides it.
    fn version_scheme(&self) -> Option<VersionScheme> {
        self.version_tables().map(VersionTables::scheme)
    }

    /// What is known of the target's enums, key renames and id forms per version; `None` for a
    /// target with none, whose entries are written as they are.
    fn version_tables(&self) -> Option<&VersionTables>;

    /// The installs found on this machine.
    fn installs(&self) -> Vec<Install>;

    /// The SDL `install` reads input through: the major version, the hints it sets, and the copy of
    /// libSDL3 it ships, which `pads` enumerates the connected pads with. `None` for a target that
    /// reads no input through SDL: a frontend, a generic target, or RetroArch on a joypad driver
    /// that is not SDL's (`udev`, its default on Linux).
    fn sdl_source(&self, _install: &Install) -> Option<SdlSource> {
        None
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
    ) -> Result<Displayed, AdapterError> {
        Ok(Displayed::default())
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
    fn stage_layout(
        &self,
        _install: &Install,
        _plan: &LayoutPlan,
        _files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        Ok(())
    }

    /// Makes game `game`'s settings file select the profile [`Adapter::stage_layout`] wrote for
    /// its layout, for a game whose layout differs from the system's. Nothing by default.
    fn stage_layout_game(
        &self,
        _install: &Install,
        _game: &str,
        _plan: &LayoutPlan,
        _files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        Ok(())
    }

    /// Whether the target runs now.
    fn is_running(&self, processes: &dyn ProcessList) -> RunState;

    /// How `check-update` probes the target, for the user's `install`: a folder the recipe links
    /// is where that install keeps it, as the Flatpak's differs from the host's.
    fn probe_recipe(&self, install: &Install) -> Result<ProbeRecipe, Unsupported>;

    /// How `install` writes controller and game ids.
    fn id_rules(&self, install: &Install) -> Result<IdRules, Unsupported>;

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
    /// several, or it does not write ids.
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
