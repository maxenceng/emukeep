//! Placing `.cht` files for a game and enabling patches and cheats by name in its settings.
//!
//! A `.cht` placed for a game is a file of its own, `<serial>.cht`, in DuckStation's patches
//! folder or its cheats folder; enabling is a line in the game's settings file. DuckStation reads
//! `Enable` from `[Patches]` and `[Cheats]`, and cheats only run when `[Cheats] EnableCheats` is
//! true. A name may be one of a file of the game's or one of the patches and cheats DuckStation
//! ships.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::installs::{self, Shipped as Archive};
use super::{GAME_FILE, cht, discs, ini};
use crate::adapters::content::{
    Placement, Shipped, Unreadable, entry_text, place as place_file, reopen, with_enable_line,
};
use crate::adapters::{AdapterError, GameFiles};
use crate::intent::{Content, NativeKey, Value};

/// What a game's content is, which decides where it goes: patches change the game, cheats are
/// the player's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Patch,
    Cheat,
}

impl Kind {
    fn section(self) -> &'static str {
        match self {
            Self::Patch => "Patches",
            Self::Cheat => "Cheats",
        }
    }
}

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
/// What a placed file stages stands for the file at its path. What DuckStation ships that cannot
/// be read only matters when the name is nowhere else: the refusal then says so, as the name may
/// be one of theirs.
fn find(game: &Game<'_>, files: &GameFiles, name: &str) -> Result<Kind, AdapterError> {
    let mut unreadable = None;
    for kind in [Kind::Patch, Kind::Cheat] {
        match has(game, files, kind, name) {
            Ok(true) => return Ok(kind),
            Ok(false) => {}
            Err(why) => unreadable = unreadable.or(Some(why)),
        }
    }
    let (target, game, name) = (game.target.to_owned(), game.id.to_owned(), name.to_owned());
    Err(match unreadable {
        Some(Unreadable { path, message }) => AdapterError::ShippedContentUnreadable {
            target,
            game,
            name,
            path,
            message,
        },
        None => AdapterError::ContentNotFound { target, game, name },
    })
}

/// Whether a file of the game in the folder of `kind`, or the shipped file of that kind, has a
/// code called `name`. The shipped file is only read when no file of the game has it.
fn has(game: &Game<'_>, files: &GameFiles, kind: Kind, name: &str) -> Result<bool, Unreadable> {
    let (folder, archive) = match kind {
        Kind::Patch => (&game.folders.patches, Archive::Patches),
        Kind::Cheat => (&game.folders.cheats, Archive::Cheats),
    };
    let named = |text: &String| cht::names(text).iter().any(|n| n == name);
    if texts_in(game, files, folder).iter().any(named) {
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
    let text = entry_text(&zip, archive_name(archive), &entry)?;
    Ok(text.as_ref().is_some_and(named))
}

fn archive_name(archive: Archive) -> &'static str {
    match archive {
        Archive::Patches => "patches.zip",
        Archive::Cheats => "cheats.zip",
        Archive::DiscSets => "discsets.yaml",
    }
}

/// The text of each file of the game in `folder`: the staged ones, and those on disk that are
/// not replaced by a staged one.
fn texts_in(game: &Game<'_>, files: &GameFiles, folder: &Path) -> Vec<String> {
    let staged = files
        .beside
        .iter()
        .filter(|file| file.path.parent() == Some(folder));
    let mut texts: Vec<String> = staged
        .clone()
        .map(|file| file.codec.render().to_owned())
        .collect();
    let mut on_disk: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| cht::is_for_game(n, game.id))
        })
        .collect();
    on_disk.sort();
    for path in on_disk {
        if staged.clone().all(|file| file.path != path)
            && let Ok(bytes) = fs::read(&path)
        {
            texts.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    texts
}
