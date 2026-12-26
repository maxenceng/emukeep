//! What `prune` reads of a target's per-game files: for each, the keys it holds with the value the
//! emulator would read without them, the controller profiles it names, or, for a file the
//! emulator reads whole instead of the one below, whether it equals that one.
//!
//! The adapter knows how its emulator layers a game's file over the global config and what it
//! ships beneath; it answers with values, and [`apply`](crate::apply) decides what to remove. A
//! layer the adapter cannot read is never guessed: the key it could set reads as
//! [`Fallback::Unknown`] and is kept.

use std::path::PathBuf;

use super::adapter::OpenFile;
use crate::intent::{NativeKey, Value};

/// A target's per-game files, read.
#[derive(Default)]
pub struct PerGame {
    pub files: Vec<GameFile>,
    /// What was left alone and why, for a person to read: a file that could not be read, or that
    /// the emulator reads by rules emukeep does not judge.
    pub warnings: Vec<String>,
}

/// A per-game file of a target, opened, with what is needed to judge it.
pub struct GameFile {
    /// What the file is for, for a person to read: the game, by the native id its file is named
    /// after, or for a RetroArch override above a game's, its content folder or its core.
    pub game: String,
    /// The ways an intent entry can name this file; see [`Reach`].
    pub reach: Vec<Reach>,
    pub file: OpenFile,
    pub reading: Reading,
}

/// How an intent entry names a game's file: by its logical file, and for a file the intent
/// names through the game, by the game too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The `key.file` of the entry.
    pub file: String,
    /// `Some(id)`: only an entry scoped to that game reaches the file. `None`: an entry of any
    /// scope that is not another game's does.
    pub game: Option<String>,
}

/// How the emulator reads a game's file.
pub enum Reading {
    /// The file's keys stack over the layers below it, so each is judged by itself.
    Keys(Keys),
    /// The emulator reads this file instead of the one below, so only the whole file is judged.
    Whole(Whole),
}

/// A file whose keys stack.
pub struct Keys {
    /// The settings the file holds that the layers below could also give.
    pub overrides: Vec<Override>,
    /// The controller profiles the file names.
    pub references: Vec<Reference>,
    /// Whether the file may be deleted once nothing is left in it.
    pub when_empty: WhenEmpty,
}

/// One key of a game's file, the value it holds and the value the emulator reads without it.
#[derive(Debug, Clone, PartialEq)]
pub struct Override {
    pub key: NativeKey,
    pub value: Value,
    pub fallback: Fallback,
}

/// What a key reads as once the game's file stops holding it.
#[derive(Debug, Clone, PartialEq)]
pub enum Fallback {
    Reads(Value),
    /// Nothing below it holds the key, or a layer that could was not readable: the emulator's
    /// built-in default decides, which emukeep does not know. The reason says which.
    Unknown(String),
}

/// A key naming a controller profile, and whether the profile's file is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub key: NativeKey,
    pub profile: String,
    /// Where the emulator looks for the profile, for a person to read.
    pub looked_in: PathBuf,
    pub exists: bool,
}

/// What becomes of a game's file once nothing is left in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenEmpty {
    Delete,
    /// The file stays, for the reason given: without it the emulator reads another file.
    Keep(String),
}

/// A file the emulator reads instead of the one below it, judged whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whole {
    /// It holds what the file the emulator would read without it holds.
    Same { as_file: PathBuf },
    /// It differs, or the file below cannot be told, for the reason given.
    Differs(String),
}

use std::path::Path;

mod ini;
mod qt;
pub(super) use ini::{IniGames, Section, ini_games};
pub(super) use qt::{QtGames, qt_games};

use super::adapter::{AdapterError, read_file};

/// The text of a file, `None` when it is not there. A file that is there and cannot be read is an
/// error, never "not there".
pub(super) fn text_if_there(
    target: &str,
    file: &str,
    path: &Path,
) -> Result<Option<String>, AdapterError> {
    match read_file(target, file, path) {
        Ok(text) => Ok(Some(text)),
        Err(AdapterError::NotFound { .. }) => Ok(None),
        Err(err) => Err(err),
    }
}

/// The names of the files of `dir` with the extension `extension`, sorted; none when the folder is
/// not there.
pub(super) fn files_named(dir: &Path, extension: &str) -> Result<Vec<PathBuf>, AdapterError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AdapterError::Io {
                path: dir.to_owned(),
                message: err.to_string(),
            });
        }
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == extension))
        .collect();
    found.sort();
    Ok(found)
}

/// Whether two files hold the same settings: the same leaves with the same values, however they
/// are laid out. A leaf one has and the other lacks makes them differ.
pub(super) fn same_settings(
    one: &dyn super::codec::Codec,
    other: &dyn super::codec::Codec,
) -> Result<bool, AdapterError> {
    let (mine, theirs) = (one.keys(), other.keys());
    if mine.len() != theirs.len() {
        return Ok(false);
    }
    for key in &mine {
        let same = match (one.get(key)?, other.get(key)?) {
            (Some(a), Some(b)) => same_value(&a, &b),
            (a, b) => a == b,
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the emulator reads two values as one: `1` and `1.0` are the same number. Both a key
/// judged against the layer under it and a file judged whole against the next one compare by it.
pub fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Integer(i), Value::Float(f)) | (Value::Float(f), Value::Integer(i)) => {
            (*i as f64) == *f
        }
        _ => a == b,
    }
}
