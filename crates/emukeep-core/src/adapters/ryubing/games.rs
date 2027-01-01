use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::globals::is_global_only;
use super::installs::Location;
use super::{CONFIG, game_scope};
use crate::adapters::codec::{self, Format};
use crate::adapters::{AdapterError, Mirrored, OpenFile};
use crate::intent::{NativeEntry, NativeKey, Setting, Value};

pub(super) fn use_global_input() -> NativeKey {
    NativeKey::new(CONFIG, None, "use_input_global_config")
}

pub(super) fn new_file(path: &Path, global: &str) -> Result<OpenFile, AdapterError> {
    let mut codec = codec::open(Format::Json, CONFIG, global)?;
    codec.set(&use_global_input(), &Value::Boolean(true))?;
    Ok(OpenFile {
        path: path.to_owned(),
        original: String::new(),
        codec,
    })
}

pub(super) fn inherited(global: &[NativeEntry], game: &str, own: &[&NativeEntry]) -> Mirrored {
    if own.is_empty() {
        return Mirrored {
            entries: Vec::new(),
            warnings: Vec::new(),
        };
    }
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

pub(super) fn others(games: &Path, named: &[&str]) -> io::Result<Vec<(String, PathBuf)>> {
    let entries = match fs::read_dir(games) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let file = entry.path().join(CONFIG);
        let absent = fs::metadata(&file).is_err_and(|err| {
            matches!(
                err.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            )
        });
        if !absent && !named.contains(&id.as_str()) {
            found.push((id, file));
        }
    }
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

    #[test]
    fn a_games_file_that_cannot_be_looked_at_is_kept_and_one_that_is_not_there_is_not() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("looping").join(CONFIG);
        fs::create_dir_all(dir.path().join("empty")).expect("create");
        fs::create_dir_all(file.parent().expect("a parent")).expect("create");
        std::os::unix::fs::symlink(&file, &file).expect("link to itself");
        fs::write(dir.path().join("stray.txt"), "").expect("write");
        assert_eq!(
            others(dir.path(), &[]).expect("read"),
            [("looping".to_owned(), file)]
        );
    }
}
