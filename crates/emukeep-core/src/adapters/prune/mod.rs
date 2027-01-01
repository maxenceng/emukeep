use std::path::PathBuf;

use super::adapter::OpenFile;
use crate::intent::{NativeKey, Value};

#[derive(Default)]
pub struct PerGame {
    pub files: Vec<GameFile>,
    pub warnings: Vec<String>,
}

pub struct GameFile {
    pub game: String,
    pub reach: Vec<Reach>,
    pub file: OpenFile,
    pub reading: Reading,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    pub file: String,
    pub game: Option<String>,
}

pub enum Reading {
    Keys(Keys),
    Whole(Whole),
}

pub struct Keys {
    pub overrides: Vec<Override>,
    pub references: Vec<Reference>,
    pub when_empty: WhenEmpty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Override {
    pub key: NativeKey,
    pub value: Value,
    pub fallback: Fallback,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fallback {
    Reads(Value),
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub key: NativeKey,
    pub profile: String,
    pub looked_in: PathBuf,
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenEmpty {
    Delete,
    Keep(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whole {
    Same { as_file: PathBuf },
    Differs(String),
}

use std::path::Path;

mod ini;
mod qt;
pub(super) use ini::{IniGames, Section, ini_games};
pub(super) use qt::{QtGames, qt_games};

use super::adapter::{AdapterError, read_file};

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

pub fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Integer(i), Value::Float(f)) | (Value::Float(f), Value::Integer(i)) => {
            (*i as f64) == *f
        }
        _ => a == b,
    }
}
