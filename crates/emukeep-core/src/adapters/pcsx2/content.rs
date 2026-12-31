//! Placing `.pnach` files for a game and enabling patches and cheats by name in its settings.
//!
//! A `.pnach` placed for a game is a file of its own, `<serial>_<crc>.pnach`, in PCSX2's patches
//! folder or its cheats folder; enabling is a line in the game's settings file. PCSX2 reads
//! `Enable` from `[Patches]` and `[Cheats]` and then drops from the patches what `Disable` in
//! `[Patches]` lists; cheats only run when `EnableCheats` is true.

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

/// What staging a game's content needs of the install: its folders, and the patches it ships.
pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub folders: installs::Folders,
    /// Reads the patches PCSX2 ships. Asked for only when the game's own files do not settle it,
    /// as reading them may run an AppImage's runtime.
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

/// Stages the file `relative` of `files/` as the game's `.pnach`, in the cheats folder when its
/// parent folder is called `cheats` and in the patches folder otherwise.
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

/// Turns `name` on in the game's settings: under `[Patches]` when a patch of the game has the
/// name, else under `[Cheats]`, which also turns cheats on for the game.
fn enable(game: &Game<'_>, files: &mut GameFiles, name: &str) -> Result<(), AdapterError> {
    let kind = find(game, files, name)?;
    let mut text = files.settings_file_mut()?.codec.render().to_owned();
    if kind == Kind::Patch {
        // PCSX2 drops what `Disable` lists after reading `Enable`, so a name in both stays off.
        for section in ini::spellings(&text, "Patches") {
            text = remove_lines(&text, &section, |line| ini::is_entry(line, "Disable", name));
        }
    }
    let text = with_enable_line(&ini::Dialect, &text, kind.section(), name, name);
    reopen(files.settings_file_mut()?, &text)?;
    if kind == Kind::Cheat {
        // PCSX2 ignores `[Cheats]` unless the game says so.
        let (section, key) = ini::place_of(&text, "EmuCore", "EnableCheats");
        let key = NativeKey::new(GAME_FILE, Some(&section), &key);
        files
            .settings_file_mut()?
            .codec
            .set(&key, &Value::Boolean(true))?;
    }
    Ok(())
}

/// Which kind of content `name` is for the game: a patch when one is named so, else a cheat.
/// What a placed file stages stands for the file at its path, and the patches PCSX2 ships count
/// unless a file of the game has an unnamed patch, as PCSX2 does. Shipped patches that cannot be
/// read only matter when the name is nowhere else: the refusal then says so, as the name may be
/// one of theirs.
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

/// The text of each file of the game in `folder`, which PCSX2 tells by its serial and CRC.
fn game_texts(game: &Game<'_>, files: &GameFiles, folder: &Path) -> Vec<String> {
    let (serial, crc) = game.id.split_once('_').unwrap_or((game.id, ""));
    texts_in(files, folder, &|n| pnach::is_for_game(n, serial, crc))
}

/// The text of the game's entry in the patches PCSX2 ships: the one named with the serial, else
/// the one named with the CRC alone, as PCSX2 looks for them.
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
