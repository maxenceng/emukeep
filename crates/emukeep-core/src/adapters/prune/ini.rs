//! The per-game files of an emulator whose settings are INI files read in layers (PCSX2 and
//! DuckStation): a game's file over the input profile it names, over the base config. Its
//! `LayeredSettingsInterface` takes the first layer that holds a key, the game's, then the input
//! profile's, then the base's.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::{files_named, text_if_there};
use crate::adapters::adapter::AdapterError;
use crate::adapters::codec::{self, Format, infer_value};
use crate::adapters::{
    Fallback, GameFile, Keys, OpenFile, Override, PerGame, Reach, Reading, Reference, WhenEmpty,
};
use crate::intent::NativeKey;

/// How an emulator reads the lines of a key in a file's text: one value for each line it is on.
pub(crate) type Reader = fn(&str, &str, &str) -> Vec<String>;

/// What `prune` needs to know of an INI emulator.
pub(crate) struct IniGames<'a> {
    pub target: &'a str,
    /// The logical file of a game's settings.
    pub logical: &'a str,
    pub reader: Reader,
    /// The base config: its logical name and where it is.
    pub base: (&'a str, PathBuf),
    pub games: PathBuf,
    pub profiles: PathBuf,
    /// Where a game's file names its input profile.
    pub profile_key: (&'a str, &'a str),
    /// Where a game's file says it keeps its own controller settings instead, which switches the
    /// profile off.
    pub own_controls_key: Option<(&'a str, &'a str)>,
    /// How the emulator reads a section's keys, given the text of the profile the game names (when
    /// it is a layer).
    pub section: fn(&str, Option<&str>) -> Section,
}

/// How the emulator reads the keys of one section of a game's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    /// Through the layers: the game's file, the input profile, the base config.
    Layered,
    /// The game's file over the base config, with the input profile left out.
    OverBase,
    /// From one file alone, picked by a setting, never layered: a key the game's file holds is
    /// read from nothing else when that file is the one picked, so no layer judges it.
    OneFile(&'static str),
}

/// The per-game files of `games`, each judged against the profile it names and the base config.
pub(crate) fn ini_games(games: &IniGames<'_>) -> Result<PerGame, AdapterError> {
    let (base_name, base_path) = &games.base;
    let base = text_if_there(games.target, base_name, base_path)?;
    let mut found = PerGame::default();
    for path in files_named(&games.games, "ini")? {
        let Some(id) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        let Some(text) = text_if_there(games.target, games.logical, &path)? else {
            continue;
        };
        let codec = match codec::open(Format::Ini, games.logical, &text) {
            Ok(codec) => codec,
            Err(err) => {
                found.warnings.push(format!(
                    "{} left alone, it cannot be read: {err}",
                    path.display()
                ));
                continue;
            }
        };
        let keys = keys_of(games, &text, codec.keys(), base.as_deref())?;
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
    games: &IniGames<'_>,
    text: &str,
    held: Vec<NativeKey>,
    base: Option<&str>,
) -> Result<Keys, AdapterError> {
    let read = games.reader;
    let (profile_section, profile_key) = games.profile_key;
    let named = read(text, profile_section, profile_key)
        .into_iter()
        .next()
        .filter(|name| !name.is_empty());
    let own_controls = games
        .own_controls_key
        .is_some_and(|(section, key)| read(text, section, key).iter().any(|v| v == "true"));
    let mut references = Vec::new();
    let mut profile_text = None;
    if let Some(name) = &named {
        let path = games.profiles.join(format!("{name}.ini"));
        let exists = path.is_file();
        if exists && !own_controls {
            profile_text = text_if_there(games.target, games.logical, &path)?;
        }
        references.push(Reference {
            key: NativeKey::new(games.logical, Some(profile_section), profile_key),
            profile: name.clone(),
            looked_in: games.profiles.clone(),
            exists,
        });
    }
    let mut seen = BTreeSet::new();
    let mut overrides = Vec::new();
    for key in held {
        let Some(section) = key.section.as_deref() else {
            continue;
        };
        let spelled = (section.to_ascii_lowercase(), key.key.to_ascii_lowercase());
        if !seen.insert(spelled) || is_profile_key(section, &key.key, games.profile_key) {
            continue;
        }
        let mut values = read(text, section, &key.key);
        // A key repeated is a list (a binding, a patch name), which is not judged one line at a time.
        let (Some(value), true) = (values.pop(), values.is_empty()) else {
            continue;
        };
        let fallback = match (games.section)(section, profile_text.as_deref()) {
            Section::Layered => fallback(read, section, &key.key, [profile_text.as_deref(), base]),
            Section::OverBase => fallback(read, section, &key.key, [None, base]),
            Section::OneFile(why) => Fallback::Unknown(why.to_owned()),
        };
        overrides.push(Override {
            key: NativeKey::new(games.logical, Some(section), &key.key),
            value: infer_value(&value),
            fallback,
        });
    }
    Ok(Keys {
        overrides,
        references,
        when_empty: WhenEmpty::Delete,
    })
}

fn is_profile_key(section: &str, key: &str, (want_section, want_key): (&str, &str)) -> bool {
    section.eq_ignore_ascii_case(want_section) && key.eq_ignore_ascii_case(want_key)
}

/// What the layers under a game's file read for the key: the first that holds it.
fn fallback(read: Reader, section: &str, key: &str, layers: [Option<&str>; 2]) -> Fallback {
    for text in layers.into_iter().flatten() {
        let mut values = read(text, section, key);
        match (values.pop(), values.is_empty()) {
            (None, _) => continue,
            (Some(value), true) => return Fallback::Reads(infer_value(&value)),
            (Some(_), false) => {
                return Fallback::Unknown("the layer below holds it on several lines".to_owned());
            }
        }
    }
    Fallback::Unknown(
        "no layer below holds it, so the emulator's own default decides, which is not known"
            .to_owned(),
    )
}
