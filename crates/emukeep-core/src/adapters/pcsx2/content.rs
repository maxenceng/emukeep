//! Placing `.pnach` files for a game and enabling patches and cheats by name in its settings.
//!
//! A `.pnach` placed for a game is a file of its own, `<serial>_<crc>.pnach`, in PCSX2's patches
//! folder or its cheats folder; enabling is a line in the game's settings file. PCSX2 reads
//! `Enable` from `[Patches]` and `[Cheats]` and then drops from the patches what `Disable` in
//! `[Patches]` lists; cheats only run when `EnableCheats` is true.

use std::fs;
use std::path::{Path, PathBuf};

use super::pnach;
use super::{GAME_FILE, ini, installs};
use crate::adapters::content::{
    Placement, Shipped, Unreadable, entry_text, place as place_file, reopen, with_enable_line,
};
use crate::adapters::inilines::remove_lines;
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
        Content::Enable(name) => enable(game, files, name),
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
    let mut text = files.settings.codec.render().to_owned();
    if kind == Kind::Patch {
        // PCSX2 drops what `Disable` lists after reading `Enable`, so a name in both stays off.
        for section in ini::spellings(&text, "Patches") {
            text = remove_lines(&text, &section, |line| ini::is_entry(line, "Disable", name));
        }
    }
    let text = with_enable_line(&ini::Dialect, &text, kind.section(), name, name);
    reopen(&mut files.settings, &text)?;
    if kind == Kind::Cheat {
        // PCSX2 ignores `[Cheats]` unless the game says so.
        let (section, key) = ini::place_of(&text, "EmuCore", "EnableCheats");
        let key = NativeKey::new(GAME_FILE, Some(&section), &key);
        files.settings.codec.set(&key, &Value::Boolean(true))?;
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
    let patches = texts_in(game, files, &game.folders.patches);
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
    if has(&texts_in(game, files, &game.folders.cheats)) {
        return Ok(Kind::Cheat);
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

/// The text of each file of the game in `folder`: the staged ones, and those on disk that are
/// not replaced by a staged one.
fn texts_in(game: &Game<'_>, files: &GameFiles, folder: &Path) -> Vec<String> {
    let (serial, crc) = game.id.split_once('_').unwrap_or((game.id, ""));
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
                .is_some_and(|n| pnach::is_for_game(n, serial, crc))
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
