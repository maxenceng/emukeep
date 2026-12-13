//! Placing `.cht` files for a game and enabling patches and cheats by name in its settings.
//!
//! A `.cht` placed for a game is a file of its own, `<serial>.cht`, in DuckStation's patches
//! folder or its cheats folder; enabling is a line in the game's settings file. DuckStation reads
//! `Enable` from `[Patches]` and `[Cheats]`, and cheats only run when `[Cheats] EnableCheats` is
//! true. A name may be one of a file of the game's or one of the patches and cheats DuckStation
//! ships.

use std::path::Path;
use std::sync::Arc;

use super::installs::{self, Shipped as Archive};
use super::{GAME_FILE, cht, discs, ini};
use crate::adapters::content::{
    Kind, Placement, Shipped, Unreadable, entry_text, not_found, place as place_file, reopen,
    texts_in, with_enable_line,
};
use crate::adapters::{AdapterError, GameFiles};
use crate::intent::{Content, NativeKey, Value};

/// What staging a game's content needs of the install: its folders, and what it ships.
pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub folders: installs::Folders,
    /// The text of the main `settings.ini`, which game settings are laid over.
    pub config: String,
    /// Reads what DuckStation ships. Asked for only when the game's own files do not settle it,
    /// as reading it may run an AppImage's runtime.
    pub zip: &'a dyn Fn(Archive) -> Shipped,
    pub discsets: &'a dyn Fn() -> Result<Arc<Vec<u8>>, Unreadable>,
}

pub(super) fn stage(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    content: &Content,
) -> Result<(), AdapterError> {
    match content {
        Content::Place(relative) => place(game, files, source, relative),
        Content::Enable(name) => enable(game, files, name),
    }
}

/// Stages the file `relative` of `files/` as the game's `.cht`, in the cheats folder when its
/// parent folder is called `cheats` and in the patches folder otherwise. A later disc is fine:
/// DuckStation looks for these by the serial of the disc that runs.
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

/// Turns `name` on in the game's settings: under `[Patches]` when a patch of the game has the
/// name, else under `[Cheats]`, which also turns cheats on for the game.
fn enable(game: &Game<'_>, files: &mut GameFiles, name: &str) -> Result<(), AdapterError> {
    // A later disc has no settings of its own to write to.
    discs::settings_file(
        game.target,
        game.id,
        &game.folders.game_settings,
        game.discsets,
    )?;
    let kind = find(game, files, name)?;
    let text = files.settings.codec.render().to_owned();
    let text = with_enable_line(
        &ini::Dialect,
        &text,
        kind.section(),
        name,
        &ini::written(name),
    );
    reopen(&mut files.settings, &text)?;
    if kind == Kind::Cheat {
        let key = NativeKey::new(GAME_FILE, Some("Cheats"), "EnableCheats");
        files.settings.codec.set(&key, &Value::Boolean(true))?;
    }
    Ok(())
}

/// Which kind of content `name` is for the game: a patch when one is named so, else a cheat.
/// What a placed file stages stands for the file at its path. What DuckStation ships is read only
/// when the game's own files do not have the name; when it cannot be read, the refusal says so,
/// as the name may be one of its.
fn find(game: &Game<'_>, files: &GameFiles, name: &str) -> Result<Kind, AdapterError> {
    // Patches come first, so a name is only a cheat once it is known not to be a patch: shipped
    // patches that cannot be read stop the search rather than let a patch be enabled as a cheat.
    for kind in [Kind::Patch, Kind::Cheat] {
        match has(game, files, kind, name) {
            Ok(true) => return Ok(kind),
            Ok(false) => {}
            Err(why) => return Err(not_found(game.target, game.id, name, Some(why))),
        }
    }
    Err(not_found(game.target, game.id, name, None))
}

/// Whether a file of the game in the folder of `kind`, or the shipped file of that kind, has a
/// code called `name`. The shipped file is only read when no file of the game has it.
fn has(game: &Game<'_>, files: &GameFiles, kind: Kind, name: &str) -> Result<bool, Unreadable> {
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
    // DuckStation reads the cheats it ships unless told not to; the game's settings come first.
    let database = ini::first(
        files.settings.codec.render(),
        "Cheats",
        "LoadCheatsFromDatabase",
    )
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
