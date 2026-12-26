//! Dolphin's per-game files for `prune`.
//!
//! Dolphin reads a game's settings as layers (`ConfigManager.cpp`, `GameConfigLoader.cpp`): the
//! base (`Dolphin.ini`, `GFX.ini`), then the `GameSettings` Dolphin ships (`G.ini`, `<ABC>.ini`,
//! `<ID>.ini`, `<ID>r<n>.ini`), then the user's of the same names. A user's file holds a key
//! above everything but a higher user file, so removing it reads the next one that holds it. The
//! sections of a game's file name a base file by `INIToSectionMap`; `Controls` has none, and
//! `[Controls] PadProfileN`, `GBAProfileN` and `WiimoteProfileN` name a profile Dolphin reads
//! from `Config/Profiles/<kind>/<name>.ini` and reports as missing in a dialog when it is not.

use std::path::Path;

use super::{AdapterError, DolphinAdapter, Install, game, keys::GAME_FILE};
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::prune::{files_named, text_if_there};
use crate::adapters::{
    Fallback, GameFile, Keys, OpenFile, Override, PerGame, Reach, Reading, Reference, WhenEmpty,
};
use crate::intent::{NativeKey, Value};

/// The base file and section a game's section is read from (`INIToSectionMap`).
const SECTIONS: [(&str, &str, &str); 9] = [
    ("Core", "Dolphin.ini", "Core"),
    ("DSP", "Dolphin.ini", "DSP"),
    ("Display", "Dolphin.ini", "Display"),
    ("Video_Hardware", "GFX.ini", "Hardware"),
    ("Video_Settings", "GFX.ini", "Settings"),
    ("Video_Enhancements", "GFX.ini", "Enhancements"),
    ("Video_Stereoscopy", "GFX.ini", "Stereoscopy"),
    ("Video_Hacks", "GFX.ini", "Hacks"),
    ("Video", "GFX.ini", "GameSpecific"),
];

/// Keys of a game's file that Dolphin reads from somewhere else than the base file of the same
/// name (`INIToLocationMap`): the console's own settings (SYSCONF), another name for a setting,
/// the controller ports.
const ELSEWHERE: [(&str, &str); 6] = [
    ("Core", "ProgressiveScan"),
    ("Core", "PAL60"),
    ("Core", "HLE_BS2"),
    ("Core", "GameCubeLanguage"),
    ("Wii", "Widescreen"),
    ("Wii", "Language"),
];

/// The controller profiles a game's file names: the key's prefix, and the folder under `Profiles`.
const PROFILES: [(&str, &str); 3] = [
    ("PadProfile", "GCPad"),
    ("GBAProfile", "GBA"),
    ("WiimoteProfile", "Wiimote"),
];

impl DolphinAdapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(found) = self.found(install) else {
            return Ok(None);
        };
        let config = install
            .files
            .get("Dolphin.ini")
            .and_then(|path| path.parent())
            .map(Path::to_owned);
        let base = Base::read(&self.name, install)?;
        let shipped = match &found.sys_game_settings {
            Some(dir) => Some(Shipped::read(dir)?),
            None => None,
        };
        let mut per_game = PerGame::default();
        for path in files_named(&found.game_settings, "ini")? {
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            // The files of a prefix (`GAL.ini`) and of a revision are layers of the games under
            // them, which are not judged: only a game's own file is.
            if game::check(id).is_err() {
                continue;
            }
            let Some(text) = text_if_there(&self.name, GAME_FILE, &path)? else {
                continue;
            };
            let codec = match codec::open(Format::Ini, GAME_FILE, &text) {
                Ok(codec) => codec,
                Err(err) => {
                    per_game.warnings.push(format!(
                        "{} left alone, it cannot be read: {err}",
                        path.display()
                    ));
                    continue;
                }
            };
            let user = UserLayers::read(&found.game_settings, id)?;
            let keys = judge(
                codec.as_ref(),
                id,
                &base,
                shipped.as_ref(),
                &user,
                config.as_deref(),
            )?;
            per_game.files.push(GameFile {
                game: id.to_owned(),
                reach: vec![Reach {
                    file: GAME_FILE.to_owned(),
                    game: Some(id.to_owned()),
                }],
                file: OpenFile {
                    path,
                    original: text,
                    codec,
                },
                reading: Reading::Keys(keys),
            });
        }
        Ok(Some(per_game))
    }
}

/// `Dolphin.ini` and `GFX.ini`, each read when there.
struct Base {
    files: Vec<(&'static str, Option<Box<dyn Codec>>)>,
}

impl Base {
    fn read(target: &str, install: &Install) -> Result<Self, AdapterError> {
        let mut files = Vec::new();
        for name in ["Dolphin.ini", "GFX.ini"] {
            let codec = match install.files.get(name) {
                Some(path) => match text_if_there(target, name, path)? {
                    Some(text) => Some(codec::open(Format::Ini, name, &text)?),
                    None => None,
                },
                None => None,
            };
            files.push((name, codec));
        }
        Ok(Self { files })
    }

    fn get(&self, file: &str, section: &str, key: &str) -> Result<Option<Value>, AdapterError> {
        let Some((_, Some(codec))) = self.files.iter().find(|(name, _)| *name == file) else {
            return Ok(None);
        };
        Ok(codec.get(&NativeKey::new(file, Some(section), key))?)
    }

    /// Whether the file is there to be read.
    fn has(&self, file: &str) -> bool {
        self.files
            .iter()
            .any(|(name, codec)| *name == file && codec.is_some())
    }
}

/// The `GameSettings` Dolphin ships: every `.ini` of the folder, by file name.
struct Shipped {
    files: Vec<(String, Box<dyn Codec>)>,
}

impl Shipped {
    fn read(dir: &Path) -> Result<Self, AdapterError> {
        let mut files = Vec::new();
        for path in files_named(dir, "ini")? {
            let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            let text = std::fs::read(&path).map_err(|err| AdapterError::Io {
                path: path.clone(),
                message: err.to_string(),
            })?;
            // A shipped file that is not text names nothing a key could be read from.
            let text = String::from_utf8_lossy(&text).into_owned();
            files.push((name, codec::open(Format::Ini, GAME_FILE, &text)?));
        }
        Ok(Self { files })
    }

    fn named(&self, name: &str) -> Option<&dyn Codec> {
        self.files
            .iter()
            .find(|(file, _)| file == name)
            .map(|(_, codec)| codec.as_ref())
    }

    /// The files of the games of id `id` at other revisions (`<id>r<n>`).
    fn revisions<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a dyn Codec> {
        self.files
            .iter()
            .filter(move |(name, _)| {
                name.strip_prefix(id)
                    .and_then(|rest| rest.strip_prefix('r'))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(|(_, codec)| codec.as_ref())
    }
}

/// The user's own files under a game's, which Dolphin merges beneath it: `<G>.ini`, `<GAL>.ini`.
struct UserLayers {
    /// Highest first.
    files: Vec<Box<dyn Codec>>,
}

impl UserLayers {
    fn read(dir: &Path, id: &str) -> Result<Self, AdapterError> {
        let mut files = Vec::new();
        for name in [&id[..3], &id[..1]] {
            let path = dir.join(format!("{name}.ini"));
            if let Some(text) = text_if_there("dolphin", GAME_FILE, &path)? {
                files.push(codec::open(Format::Ini, GAME_FILE, &text)?);
            }
        }
        Ok(Self { files })
    }
}

fn judge(
    file: &dyn Codec,
    id: &str,
    base: &Base,
    shipped: Option<&Shipped>,
    user: &UserLayers,
    config: Option<&Path>,
) -> Result<Keys, AdapterError> {
    let mut overrides = Vec::new();
    let mut references = Vec::new();
    for held in file.keys() {
        let (Some(section), key) = (held.section.as_deref(), held.key.as_str()) else {
            continue;
        };
        let native = NativeKey::new(GAME_FILE, Some(section), key);
        if section == "Controls"
            && let Some((prefix, kind)) =
                PROFILES.iter().find(|(prefix, _)| key.starts_with(prefix))
            && key.len() == prefix.len() + 1
            && key.as_bytes()[prefix.len()].is_ascii_digit()
        {
            let Some(Value::String(name)) = file.get(&native)? else {
                continue;
            };
            // Without the config folder, whether the profile is there cannot be told, so the key
            // is neither a missing reference nor judged as a setting.
            let Some(config) = config else {
                continue;
            };
            let looked_in = config.join("Profiles").join(kind);
            references.push(Reference {
                key: native,
                exists: looked_in.join(format!("{name}.ini")).exists(),
                profile: name,
                looked_in,
            });
            continue;
        }
        let Some((_, base_file, base_section)) =
            SECTIONS.iter().find(|(name, _, _)| *name == section)
        else {
            continue;
        };
        let Some(value) = file.get(&native)? else {
            continue;
        };
        let fallback = if ELSEWHERE.contains(&(section, key)) {
            Fallback::Unknown(format!(
                "Dolphin reads `{key}` from somewhere else than {base_file}"
            ))
        } else {
            fallback(
                id,
                (section, key),
                (base_file, base_section),
                base,
                shipped,
                user,
            )?
        };
        overrides.push(Override {
            key: native,
            value,
            fallback,
        });
    }
    Ok(Keys {
        overrides,
        references,
        when_empty: WhenEmpty::Delete,
    })
}

/// What `key` of `section` reads as without the game's own file: the next layer that holds it.
fn fallback(
    id: &str,
    (section, key): (&str, &str),
    (base_file, base_section): (&str, &str),
    base: &Base,
    shipped: Option<&Shipped>,
    user: &UserLayers,
) -> Result<Fallback, AdapterError> {
    let here = NativeKey::new(GAME_FILE, Some(section), key);
    // The user's files for more games than this one.
    for layer in &user.files {
        if let Some(value) = layer.get(&here)? {
            return Ok(Fallback::Reads(value));
        }
    }
    let Some(shipped) = shipped else {
        return Ok(Fallback::Unknown(
            "the GameSettings Dolphin ships cannot be read, and could set it".to_owned(),
        ));
    };
    // A file for one revision of the game sits above the others', and which one runs is not known.
    let mut revisions = Vec::new();
    for layer in shipped.revisions(id) {
        if let Some(value) = layer.get(&here)? {
            revisions.push(value);
        }
    }
    let mut below = None;
    for name in [id, &id[..3], &id[..1]] {
        if let Some(value) = shipped
            .named(name)
            .map(|l| l.get(&here))
            .transpose()?
            .flatten()
        {
            below = Some(value);
            break;
        }
    }
    let below = match below {
        Some(value) => value,
        None => {
            if !base.has(base_file) {
                return Ok(Fallback::Unknown(format!("{base_file} is not there")));
            }
            match base.get(base_file, base_section, key)? {
                Some(value) => value,
                None => {
                    return Ok(Fallback::Unknown(format!(
                        "{base_file} holds no `{key}`, so Dolphin's own default decides"
                    )));
                }
            }
        }
    };
    if revisions.iter().any(|value| *value != below) {
        return Ok(Fallback::Unknown(
            "a shipped file for one revision of the game sets it differently".to_owned(),
        ));
    }
    Ok(Fallback::Reads(below))
}
