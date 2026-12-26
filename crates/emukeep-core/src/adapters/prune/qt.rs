//! The per-game files of an emulator that keeps a game's settings in a Qt INI of its own (Eden and
//! Azahar, `custom/<TITLEID>.ini`).
//!
//! A setting a game can switch is three entries, `key\use_global`, `key\default` and `key`. The
//! emulator reads the value only when `use_global` is `false` and `default` is not `true`
//! (`ReadSettingGeneric`, `ReadGlobalSetting`); otherwise the game follows the global config.
//! Removing the override turns `use_global` back on. The global value is read as the emulator
//! reads it: a global key marked `\default` stands for the emulator's own default, which is not
//! known, so the override is kept.

use std::path::PathBuf;

use super::{files_named, text_if_there};
use crate::adapters::adapter::AdapterError;
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::{
    Fallback, GameFile, Keys, OpenFile, Override, PerGame, Reach, Reading, WhenEmpty,
};
use crate::intent::NativeKey;

/// What `prune` needs to know of such an emulator.
pub(crate) struct QtGames<'a> {
    pub target: &'a str,
    /// The logical file of a game's settings.
    pub logical: &'a str,
    /// The global config: its logical name and where it is.
    pub global: (&'a str, PathBuf),
    pub games: PathBuf,
}

/// The per-game files of `games`, each judged against the global config.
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
        let keys = keys_of(games.logical, codec.as_ref(), global.as_deref())?;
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
    logical: &str,
    file: &dyn Codec,
    global: Option<&dyn Codec>,
) -> Result<Keys, AdapterError> {
    let mut overrides = Vec::new();
    for held in file.keys() {
        let Some(base) = held.key.strip_suffix("\\use_global") else {
            continue;
        };
        let key = NativeKey::new(logical, held.section.as_deref(), base);
        // Only a setting the game really overrides has a value the emulator reads.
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
