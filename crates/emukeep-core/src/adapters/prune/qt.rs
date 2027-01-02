use std::path::PathBuf;

use super::{files_named, text_if_there};
use crate::adapters::adapter::AdapterError;
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::{
    Fallback, GameFile, Keys, OpenFile, Override, PerGame, Reach, Reading, WhenEmpty,
};
use crate::intent::NativeKey;

pub(crate) struct QtGames<'a> {
    pub target: &'a str,
    pub logical: &'a str,
    pub global: (&'a str, PathBuf),
    pub games: PathBuf,
    pub never_judged: fn(&NativeKey) -> bool,
}

pub(crate) fn qt_games(games: &QtGames<'_>) -> Result<PerGame, AdapterError> {
    let (name, path) = &games.global;
    let global = match text_if_there(games.target, name, path)? {
        Some(text) => Some(codec::open(Format::QtIni, name, &text)?),
        None => None,
    };
    let mut found = PerGame::default();
    for path in files_named(&games.games, "ini")? {
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        let Some(text) = text_if_there(games.target, games.logical, &path)? else {
            continue;
        };
        let codec = match codec::open(Format::QtIniGame, games.logical, &text) {
            Ok(codec) => codec,
            Err(err) => {
                found.warnings.push(format!(
                    "{} left alone, it cannot be read: {err}",
                    path.display()
                ));
                continue;
            }
        };
        let keys = keys_of(games, codec.as_ref(), global.as_deref())?;
        found.files.push(GameFile {
            game: id.clone(),
            reach: vec![Reach {
                file: games.logical.to_owned(),
                game: Some(id),
            }],
            file: OpenFile {
                path,
                original: text,
                codec,
            },
            reading: Reading::Keys(keys),
        });
    }
    Ok(found)
}

fn keys_of(
    games: &QtGames<'_>,
    file: &dyn Codec,
    global: Option<&dyn Codec>,
) -> Result<Keys, AdapterError> {
    let mut overrides = Vec::new();
    for held in file.keys() {
        let Some(base) = held.key.strip_suffix("\\use_global") else {
            continue;
        };
        let key = NativeKey::new(games.logical, held.section.as_deref(), base);
        if (games.never_judged)(&key) {
            continue;
        }
        let Some(value) = file.get(&key)? else {
            continue;
        };
        let fallback = match global {
            None => Fallback::Unknown("the global config is not there".to_owned()),
            Some(global) => match global.get(&key)? {
                Some(below) => Fallback::Reads(below),
                None => Fallback::Unknown(
                    "the global config holds no value for it, so the emulator's own default decides"
                        .to_owned(),
                ),
            },
        };
        overrides.push(Override {
            key,
            value,
            fallback,
        });
    }
    Ok(Keys {
        overrides,
        references: Vec::new(),
        when_empty: WhenEmpty::Delete,
    })
}
