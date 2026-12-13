use std::fs;
use std::path::{Path, PathBuf};

use super::Unreadable;
use crate::adapters::{AdapterError, GameFiles};

/// What a game's content is, which decides where it goes: patches change the game, cheats are
/// the player's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::adapters) enum Kind {
    Patch,
    Cheat,
}

impl Kind {
    /// The section of the game's settings whose `Enable` lines turn content of this kind on.
    pub fn section(self) -> &'static str {
        match self {
            Self::Patch => "Patches",
            Self::Cheat => "Cheats",
        }
    }
}

/// The text of each file of the game in `folder`, which `is_for_game` tells by its name: the
/// staged ones, and those on disk that are not replaced by a staged one. A staged file stands for
/// the file at its path, so a patch placed in a run can be enabled in the same run.
pub(in crate::adapters) fn texts_in(
    files: &GameFiles,
    folder: &Path,
    is_for_game: &dyn Fn(&str) -> bool,
) -> Vec<String> {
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
                .is_some_and(is_for_game)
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

/// The refusal for a name found nowhere: shipped content that could not be read is named, as the
/// name may be one of its; else the name is not known.
pub(in crate::adapters) fn not_found(
    target: &str,
    game: &str,
    name: &str,
    unreadable: Option<Unreadable>,
) -> AdapterError {
    let (target, game, name) = (target.to_owned(), game.to_owned(), name.to_owned());
    match unreadable {
        Some(Unreadable { path, message }) => AdapterError::ShippedContentUnreadable {
            target,
            game,
            name,
            path,
            message,
        },
        None => AdapterError::ContentNotFound { target, game, name },
    }
}
