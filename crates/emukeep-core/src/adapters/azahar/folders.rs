use std::fs;
use std::path::Path;

use crate::adapters::codec::{self, Format};
use crate::adapters::content::{source_folder, stage_folder};
use crate::adapters::{AdapterError, GameFiles, Run};
use crate::intent::{NativeKey, Value};

use super::content::Game;
use super::{CONFIG, GAME_FILE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Mods,
    Textures,
}

impl Kind {
    pub fn of(relative: &Path) -> Option<Self> {
        match relative.parent()?.file_name()?.to_str()? {
            "mods" => Some(Self::Mods),
            "textures" => Some(Self::Textures),
            _ => None,
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::Textures => "textures",
        }
    }
}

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
    let parent = destination.parent().unwrap_or(Path::new(""));
    let scratch = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_owned());
    stage_folder(game.target, game.id, files, from, destination, &scratch)?;
    if kind == Kind::Textures
        && let Some(warning) = textures_off(game, files, run)?
    {
        files.warnings.push(warning);
    }
    Ok(())
}

fn textures_off(
    game: &Game<'_>,
    files: &GameFiles,
    run: &Run<'_>,
) -> Result<Option<String>, AdapterError> {
    let key = |file| NativeKey::new(file, Some("Utility"), "custom_textures");
    let own = files.settings_file()?.codec.get(&key(GAME_FILE))?;
    let for_the_game = format!("[game.{}.\"{GAME_FILE}\".Utility]", game.id);
    let (setting, place) = match own {
        Some(value) => (Some(value), for_the_game),
        None => {
            let config = run.text(&game.location.config());
            (
                codec::open(Format::QtIni, CONFIG, &config)?.get(&key(CONFIG))?,
                format!("[\"{CONFIG}\".Utility], or under {for_the_game}"),
            )
        }
    };
    Ok((!setting.as_ref().is_some_and(is_on)).then(|| {
        format!(
            "textures placed for game `{}` are not loaded while [Utility] custom_textures is off for it: set `custom_textures = true` under {place}",
            game.id
        )
    }))
}

fn is_on(value: &Value) -> bool {
    match value {
        Value::Boolean(on) => *on,
        Value::Integer(number) => *number != 0,
        Value::String(text) => {
            !(text.is_empty() || text == "0" || text.eq_ignore_ascii_case("false"))
        }
        _ => false,
    }
}
