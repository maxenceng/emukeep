use std::path::Path;

use super::installs::{self, Shipped as Archive};
use super::{GAME_FILE, cht, ini};
use crate::adapters::content::{
    Kind, Placement, Shipped, Unreadable, entry_text, not_found, place as place_file, reopen,
    texts_in, with_enable_line,
};
use crate::adapters::{AdapterError, GameFiles};
use crate::intent::{Content, Enabling, NativeKey, Value};

pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub folders: installs::Folders,
    pub config: String,
    pub zip: &'a dyn Fn(Archive) -> Shipped,
}

pub(super) fn stage(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    content: &Content,
) -> Result<(), AdapterError> {
    match content {
        Content::Place(relative) => place(game, files, source, relative),
        Content::Enable(Enabling { name, .. }) => enable(game, files, name),
    }
}

fn place(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let file_name = format!("{}.cht", game.id);
    let placement = Placement {
        target: game.target,
        game: game.id,
        extension: "cht",
        other_extension: "content that is not a .cht file",
        patches: &game.folders.patches,
        cheats: &game.folders.cheats,
        file_name: &file_name,
    };
    place_file(&placement, files, source, relative)
}

fn enable(game: &Game<'_>, files: &mut GameFiles, name: &str) -> Result<(), AdapterError> {
    let kind = find(game, files, name)?;
    let text = files.settings_file_mut()?.codec.render().to_owned();
    let text = with_enable_line(
        &ini::Dialect,
        &text,
        kind.section(),
        name,
        &ini::written(name),
    );
    reopen(files.settings_file_mut()?, &text)?;
    if kind == Kind::Cheat {
        let key = NativeKey::new(GAME_FILE, Some("Cheats"), "EnableCheats");
        files
            .settings_file_mut()?
            .codec
            .set(&key, &Value::Boolean(true))?;
    }
    Ok(())
}

fn find(game: &Game<'_>, files: &GameFiles, name: &str) -> Result<Kind, AdapterError> {
    let settings = files.settings_file()?.codec.render();
    for kind in [Kind::Patch, Kind::Cheat] {
        match has(game, files, settings, kind, name) {
            Ok(true) => return Ok(kind),
            Ok(false) => {}
            Err(why) => return Err(not_found(game.target, game.id, name, Some(why))),
        }
    }
    Err(not_found(game.target, game.id, name, None))
}

fn has(
    game: &Game<'_>,
    files: &GameFiles,
    settings: &str,
    kind: Kind,
    name: &str,
) -> Result<bool, Unreadable> {
    let (folder, archive) = match kind {
        Kind::Patch => (&game.folders.patches, Archive::Patches),
        Kind::Cheat => (&game.folders.cheats, Archive::Cheats),
    };
    let named = |text: &String| cht::names(text).iter().any(|n| n == name);
    if texts_in(files, folder, &|n| cht::is_for_game(n, game.id))
        .iter()
        .any(named)
    {
        return Ok(true);
    }
    let database = ini::first(settings, "Cheats", "LoadCheatsFromDatabase")
        .or_else(|| ini::first(&game.config, "Cheats", "LoadCheatsFromDatabase"))
        .is_none_or(|value| ini::is_true(&value));
    if kind == Kind::Cheat && !database {
        return Ok(false);
    }
    let zip = (game.zip)(archive)?;
    let entry = format!("{}.cht", game.id);
    let text = entry_text(&zip, archive.name(), &entry)?;
    Ok(text.as_ref().is_some_and(named))
}
