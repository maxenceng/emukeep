//! A game's own `Config.json`, which Ryubing loads instead of the global one (`MainWindowViewModel`
//! loads `games/<title id>/Config.json` whole when it is there): a key it lacks is not inherited,
//! it reads as 0, false or null. So a game's file is a full copy, and the adapter keeps it one:
//!
//! - a new file starts as a copy of the global config with `use_input_global_config` on, which
//!   makes the game take the global pads (`AppHost`), so the pad ids are in one file;
//! - the intent's global entries are carried into the file of each game the intent has entries
//!   for ([`inherited`]), unless the game sets the key or Ryubing reads it from the global file
//!   only, with the game's own entries after them, which win;
//! - another game's file is never written, and one that holds another value for a global entry is
//!   warned about ([`other_files`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::globals::is_global_only;
use super::installs::Location;
use super::{CONFIG, game_scope};
use crate::adapters::codec::{self, Format};
use crate::adapters::{AdapterError, Mirrored, OpenFile};
use crate::intent::{NativeEntry, NativeKey, Setting, Value};

/// The key a new game's file turns on, so the game takes the pads of the global config.
pub(super) fn use_global_input() -> NativeKey {
    NativeKey::new(CONFIG, None, "use_input_global_config")
}

/// A game's file that is not there yet, as a copy of the global config `global` (text) with the
/// game's pads taken from it.
pub(super) fn new_file(path: &Path, global: &str) -> Result<OpenFile, AdapterError> {
    let mut codec = codec::open(Format::Json, CONFIG, global)?;
    codec.set(&use_global_input(), &Value::Boolean(true))?;
    // `original` is empty: the file is made when it is saved, and deleted if the run fails.
    Ok(OpenFile {
        path: path.to_owned(),
        original: String::new(),
        codec,
    })
}

/// What a game's file takes from the global entries: each one that Ryubing reads from a game's
/// file and that the game's own entries do not set, scoped to the game.
pub(super) fn inherited(global: &[NativeEntry], game: &str, own: &[&NativeEntry]) -> Mirrored {
    let entries = global
        .iter()
        .filter(|entry| entry.key.file == CONFIG)
        .filter(|entry| matches!(entry.setting, Setting::Set(_)))
        .filter(|entry| !is_global_only(&entry.key))
        .filter(|entry| !own.iter().any(|mine| mine.key == entry.key))
        .map(|entry| NativeEntry {
            scope: game_scope(game),
            ..entry.clone()
        })
        .collect();
    Mirrored {
        entries,
        warnings: Vec::new(),
    }
}

/// A warning for each game's `Config.json` the run does not write that holds another value for a
/// global entry the game would take: the game keeps its own until the intent names it. Reading
/// a file that cannot be read warns too, as nothing is known of it.
pub(super) fn other_files(
    location: &Location,
    named: &[&str],
    global: &[NativeEntry],
) -> Result<Vec<String>, AdapterError> {
    let wanted: Vec<(&NativeKey, &Value)> = global
        .iter()
        .filter(|entry| entry.key.file == CONFIG && !is_global_only(&entry.key))
        .filter_map(|entry| match &entry.setting {
            Setting::Set(value) => Some((&entry.key, value)),
            Setting::Unset => None,
        })
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut warnings = Vec::new();
    let games = location.games();
    let files = match others(&games, named) {
        Ok(files) => files,
        Err(err) => {
            return Ok(vec![format!(
                "{} could not be read, so whether a game there holds another value is not known: {err}",
                games.display()
            )]);
        }
    };
    for (_, file) in files {
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(err) => {
                warnings.push(format!("{} could not be read: {err}", file.display()));
                continue;
            }
        };
        let Ok(codec) = codec::open(Format::Json, CONFIG, &text) else {
            warnings.push(format!("{} could not be read as JSON", file.display()));
            continue;
        };
        for (key, value) in &wanted {
            if let Ok(Some(held)) = codec.get(key)
                && !same(&held, value)
            {
                warnings.push(format!(
                    "{} holds {} for `{key}`, not {}: the intent names no entry for this game, so it is left as it is",
                    file.display(),
                    describe(&held),
                    describe(value)
                ));
            }
        }
    }
    Ok(warnings)
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Integer(x), Value::Float(y)) | (Value::Float(y), Value::Integer(x)) => {
            (*x as f64 - y).abs() < f64::EPSILON
        }
        _ => a == b,
    }
}

fn describe(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        Value::Boolean(flag) => flag.to_string(),
        Value::Integer(number) => number.to_string(),
        Value::Float(number) => number.to_string(),
    }
}

/// The files `games` holds a game's `Config.json` of that the intent names no entry for, each
/// with its game's id.
pub(super) fn others(games: &Path, named: &[&str]) -> io::Result<Vec<(String, PathBuf)>> {
    let entries = match fs::read_dir(games) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.to_owned();
            let file = entry.path().join(CONFIG);
            (!named.contains(&id.as_str()) && file.is_file()).then_some((id, file))
        })
        .collect();
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_games_folder_that_is_missing_has_no_games_and_one_that_cannot_be_read_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let games = dir.path().join("games");
        assert_eq!(others(&games, &[]).expect("no games"), Vec::new());
        fs::write(&games, "not a folder").expect("write");
        assert!(others(&games, &[]).is_err());
    }
}
