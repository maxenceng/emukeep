//! Placing and enabling a game's content: its cheat file, and its folder of mods or textures.
//!
//! A cheat file is `cheats/<TITLEID>.txt`, which Azahar reads and also rewrites when a cheat is
//! switched in its window. The intent decides which cheats are on: a file placed from `files/`
//! has every marker taken out, and enabling a cheat adds the marker, so the next `apply`
//! restores the intent's choice over what the window left. A folder under `mods/` or `textures/`
//! of `files/` is a mod or a texture pack, placed whole (see [`folders`]).

use std::fs;
use std::path::{Component, Path};

use super::installs::Location;
use super::{cheats, folders};
use crate::adapters::adapter::read_file;
use crate::adapters::content::{TextFile, stage_text};
use crate::adapters::{AdapterError, GameFiles, OpenFile, Run, Unsupported};
use crate::intent::{Content, Enabling};

/// What staging a game's content needs of the install.
pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub location: &'a Location,
}

pub(super) fn stage(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    content: &Content,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    match content {
        Content::Place(relative) if source.join(relative).is_dir() => {
            place_folder(game, files, source, relative, run)
        }
        Content::Place(relative) => place_cheats(game, files, source, relative),
        Content::Enable(Enabling { name, .. }) => enable(game, files, name),
    }
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

/// Stages the folder `relative` as the game's mods or textures, by the name of its parent.
fn place_folder(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    let Some(kind) = folders::Kind::of(relative) else {
        return Err(AdapterError::ContentRefused {
            target: game.target.to_owned(),
            name: relative.display().to_string(),
            reason: "a folder is placed as mods or textures by its parent folder in files/, which must be named mods or textures".to_owned(),
        });
    };
    folders::place(game, kind, files, source, relative, run)
}

/// Stages the `.txt` file `relative` of `files/` as the game's cheat file, with no cheat on. The
/// file the game has is replaced, and two different files for one game are refused, as only one
/// could be kept.
fn place_cheats(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let path = source.join(relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(io_error(&path, "a cheat file is a path inside files/"));
    }
    // Whether a cheat file or a folder was meant: a missing one is no folder, so it ends up here.
    if !path.exists() {
        return Err(io_error(&path, "is not in files/"));
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
    {
        return Err(Unsupported {
            what: "content that is not a .txt cheat file or a folder",
        }
        .into());
    }
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    stage_text(
        game.target,
        game.id,
        files,
        path,
        &cheats::all_off(&text),
        game.location.cheats(game.id),
    )
}

/// Turns the cheat `name` on in the game's cheat file: the one the run stages, else the one on
/// disk. A file with no such cheat, or none, is refused and nothing is staged.
fn enable(game: &Game<'_>, files: &mut GameFiles, name: &str) -> Result<(), AdapterError> {
    let path = game.location.cheats(game.id);
    let not_found = || AdapterError::ContentNotFound {
        target: game.target.to_owned(),
        game: game.id.to_owned(),
        name: name.to_owned(),
    };
    let turned_on = |text: &str| cheats::enable(text, name).ok_or_else(not_found);
    let label = path.display().to_string();
    // A staged file replaces the one on disk, which may then be anything, so it is not read.
    if let Some(staged) = files.beside.iter_mut().find(|file| file.path == path) {
        let text = turned_on(staged.codec.render())?;
        staged.codec = Box::new(if staged.codec.is_content() {
            TextFile::new(&label, &text)
        } else {
            TextFile::edited(&label, &text)
        });
        return Ok(());
    }
    let original = match read_file(game.target, "cheats", &path) {
        Ok(text) => text,
        Err(AdapterError::NotFound { .. }) => return Err(not_found()),
        Err(err) => return Err(err),
    };
    let text = turned_on(&original)?;
    if text != original {
        let codec = Box::new(TextFile::edited(&label, &text));
        files.beside.push(OpenFile {
            path,
            original,
            codec,
        });
    }
    Ok(())
}
