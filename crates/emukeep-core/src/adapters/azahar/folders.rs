//! Placing a game's mods and texture pack. Azahar loads one folder of each kind for a game,
//! `load/mods/<TITLEID>` and `load/textures/<TITLEID>`, with no name inside it to tell two packs
//! apart. So a folder of `files/` placed for a game is that whole folder: `load/<kind>/<TITLEID>`
//! holds exactly what the folder holds, and what was there goes (merging would keep stale files
//! loaded). The folder's parent in `files/` says the kind, as `cheats` does for a cheat file.

use std::fs;
use std::path::Path;

use crate::adapters::codec::{self, Format};
use crate::adapters::content::{source_folder, stage_folder};
use crate::adapters::{AdapterError, GameFiles, Run};
use crate::intent::{NativeKey, Value};

use super::content::Game;
use super::{CONFIG, GAME_FILE};

/// What a placed folder is for, which the name of its parent in `files/` tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Mods,
    Textures,
}

impl Kind {
    /// The kind the parent folder `relative` has, when it has one.
    pub fn of(relative: &Path) -> Option<Self> {
        match relative.parent()?.file_name()?.to_str()? {
            "mods" => Some(Self::Mods),
            "textures" => Some(Self::Textures),
            _ => None,
        }
    }

    /// The folder of `load` that holds this kind, which is also what the parent is called.
    fn folder(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::Textures => "textures",
        }
    }
}

/// Stages the folder `relative` of `source` (the intent's `files/`) as the game's folder of `kind`.
pub(super) fn place(
    game: &Game<'_>,
    kind: Kind,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    let (from, _) = source_folder(
        source,
        relative,
        "a mod or a texture pack is a folder inside files/",
        "a mod or a texture pack that is not a folder",
    )?;
    let destination = game.location.load_folder(kind.folder(), game.id);
    // Beside the folder's own parent, and when that is a link beside what it leads to: a rename
    // across filesystems fails.
    let parent = destination.parent().unwrap_or(Path::new(""));
    let scratch = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_owned());
    if let Err(known) = stage_folder(files, from.clone(), destination.clone(), &scratch)? {
        return Err(AdapterError::ContentRefused {
            target: game.target.to_owned(),
            name: relative.display().to_string(),
            reason: format!(
                "game `{}` has one folder of {}, and {} is already placed for it: {} is a second, different one",
                game.id,
                kind.folder(),
                known.display(),
                from.display()
            ),
        });
    }
    if kind == Kind::Textures
        && let Some(warning) = textures_off(game, files, run)?
    {
        files.warnings.push(warning);
    }
    Ok(())
}

/// The warning for a texture folder that Azahar would not load, when custom textures are off for
/// the game once the run is done: its own `[Utility] custom_textures` when it sets one, else the
/// global one, which is off when it is not there.
fn textures_off(
    game: &Game<'_>,
    files: &GameFiles,
    run: &Run<'_>,
) -> Result<Option<String>, AdapterError> {
    let key = |file| NativeKey::new(file, Some("Utility"), "custom_textures");
    let own = files.settings.codec.get(&key(GAME_FILE))?;
    let config = game.location.config();
    let setting = match own {
        Some(value) => Some(value),
        None => codec::open(Format::QtIni, CONFIG, &run.text(&config))?.get(&key(CONFIG))?,
    };
    let on = match setting {
        Some(Value::Boolean(on)) => on,
        Some(Value::String(text)) => text.eq_ignore_ascii_case("true"),
        _ => false,
    };
    Ok((!on).then(|| {
        format!(
            "textures placed for game `{}` are not loaded while [Utility] custom_textures is off for it: set `custom_textures = true` under [\"qt-config.ini\".Utility], or for the game",
            game.id
        )
    }))
}
