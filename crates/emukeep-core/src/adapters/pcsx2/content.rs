use std::path::Path;

use super::pnach;
use super::{GAME_FILE, ini, installs};
use crate::adapters::content::{
    Kind, Placement, Shipped, Unreadable, entry_text, not_found, place as place_file, reopen,
    texts_in, with_enable_line,
};
use crate::adapters::inilines::remove_lines;
use crate::adapters::{AdapterError, GameFiles};
use crate::intent::{Content, Enabling, NativeKey, Value};

pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub folders: installs::Folders,
    pub shipped: &'a dyn Fn() -> Shipped,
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
    let file_name = format!("{}.pnach", game.id);
    let placement = Placement {
        target: game.target,
        game: game.id,
        extension: "pnach",
        other_extension: "content that is not a .pnach file",
        patches: &game.folders.patches,
        cheats: &game.folders.cheats,
        file_name: &file_name,
    };
    place_file(&placement, files, source, relative)
}

fn enable(game: &Game<'_>, files: &mut GameFiles, name: &str) -> Result<(), AdapterError> {
    let kind = find(game, files, name)?;
    let mut text = files.settings_file_mut()?.codec.render().to_owned();
    if kind == Kind::Patch {
        for section in ini::spellings(&text, "Patches") {
            text = remove_lines(&text, &section, |line| ini::is_entry(line, "Disable", name));
        }
    }
    let text = with_enable_line(&ini::Dialect, &text, kind.section(), name, name);
    reopen(files.settings_file_mut()?, &text)?;
    if kind == Kind::Cheat {
        let (section, key) = ini::place_of(&text, "EmuCore", "EnableCheats");
        let key = NativeKey::new(GAME_FILE, Some(&section), &key);
        files
            .settings_file_mut()?
            .codec
            .set(&key, &Value::Boolean(true))?;
    }
    Ok(())
}

fn find(game: &Game<'_>, files: &GameFiles, name: &str) -> Result<Kind, AdapterError> {
    let has = |texts: &[String]| {
        texts
            .iter()
            .any(|text| pnach::names(text).iter().any(|n| n == name))
    };
    let patches = game_texts(game, files, &game.folders.patches);
    if has(&patches) {
        return Ok(Kind::Patch);
    }
    let mut unreadable = None;
    if !patches.iter().any(|text| pnach::has_unlabelled_patch(text)) {
        match shipped_text(game) {
            Ok(text) if has(text.as_slice()) => return Ok(Kind::Patch),
            Ok(_) => {}
            Err(why) => unreadable = Some(why),
        }
    }
    if has(&game_texts(game, files, &game.folders.cheats)) {
        return Ok(Kind::Cheat);
    }
    Err(not_found(game.target, game.id, name, unreadable))
}

fn game_texts(game: &Game<'_>, files: &GameFiles, folder: &Path) -> Vec<String> {
    let (serial, crc) = game.id.split_once('_').unwrap_or((game.id, ""));
    texts_in(files, folder, &|n| pnach::is_for_game(n, serial, crc))
}

fn shipped_text(game: &Game<'_>) -> Result<Option<String>, Unreadable> {
    let zip = (game.shipped)()?;
    let crc = game.id.split_once('_').map_or("", |(_, crc)| crc);
    for entry in [format!("{}.pnach", game.id), format!("{crc}.pnach")] {
        if let Some(text) = entry_text(&zip, "patches.zip", &entry)? {
            return Ok(Some(text));
        }
    }
    Ok(None)
}
