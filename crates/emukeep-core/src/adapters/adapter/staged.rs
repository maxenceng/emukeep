//! What one run of `apply` stages for an install, in memory, before anything is saved.

use std::path::{Path, PathBuf};

use crate::adapters::codec::Codec;
use crate::adapters::content::PlacedFolder;
use crate::intent::{Enabling, NativeEntry, NativeKey, Setting, Value};

/// What a write of some entries also needs, as [`Adapter::mirror`] says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mirrored {
    /// The entries to write besides the ones asked for: the copy of each into the file the target's
    /// own scripts read.
    pub entries: Vec<NativeEntry>,
    /// What the run goes on despite, for a person to read: an entry that has no copy.
    pub warnings: Vec<String>,
}

/// A player an adapter unplugged, as no connected pad fills its slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unplugged {
    /// From 1.
    pub player: usize,
    /// The system whose controller the player was unplugged from.
    pub system: String,
}

impl Unplugged {
    /// The player in slot `slot`, from 0, of `system`.
    pub fn new(slot: usize, system: &str) -> Self {
        Self {
            player: slot + 1,
            system: system.to_owned(),
        }
    }
}

/// What the native entries of a run set, by key. A layout reads it where a hand-written entry wins
/// over it: the keys that say whether a player is plugged in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pins(Vec<(NativeKey, Option<Value>)>);

impl Pins {
    pub fn of<'a>(entries: impl IntoIterator<Item = &'a NativeEntry>) -> Self {
        Self(
            entries
                .into_iter()
                .map(|entry| {
                    let value = match &entry.setting {
                        Setting::Set(value) => Some(value.clone()),
                        Setting::Unset => None,
                    };
                    (entry.key.clone(), value)
                })
                .collect(),
        )
    }

    /// What an entry sets `key` of `section` of the logical file `file` to: `Some(None)` when one
    /// says the key must be absent, `None` when no entry names it. Names are compared without
    /// case, as the emulators read them.
    pub fn get(&self, file: &str, section: &str, key: &str) -> Option<Option<&Value>> {
        self.0
            .iter()
            .find(|(named, _)| {
                named.file == file
                    && named
                        .section
                        .as_deref()
                        .is_some_and(|named| named.eq_ignore_ascii_case(section))
                    && named.key.eq_ignore_ascii_case(key)
            })
            .map(|(_, value)| value.as_ref())
    }

    /// Whether an entry names the key, whatever it sets.
    pub fn has(&self, file: &str, section: &str, key: &str) -> bool {
        self.get(file, section, key).is_some()
    }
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
    /// What the run has turned on for the game so far, as [`GlobalFiles::enabled`] is for the
    /// target: a target whose intent decides a game's whole set re-decides it from these at each
    /// name, since a file placed for the game earlier in the run is staged but not yet decided.
    pub enabled: Vec<Enabling>,
    /// What the run's entries for every game set.
    pub pins: Pins,
    /// What the entries of this game alone set.
    pub own_pins: Pins,
    /// The players the game's layout unplugged.
    pub unplugged: Vec<Unplugged>,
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
            enabled: Vec::new(),
            pins: Pins::default(),
            own_pins: Pins::default(),
            unplugged: Vec::new(),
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
    /// What the run's entries for every game set.
    pub pins: Pins,
    /// The players the layouts unplugged.
    pub unplugged: Vec<Unplugged>,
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
            pins: Pins::default(),
            unplugged: Vec::new(),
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
