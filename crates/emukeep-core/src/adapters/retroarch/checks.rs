//! What the run as a whole says about RetroArch's files: where an entry on a wider file has to
//! be carried into a narrower one, and which files RetroArch will not read.
//!
//! RetroArch reads the narrowest options or remap file it finds and never merges it with the
//! wider ones. So when the intent sets a key for a core and also names a game's or a folder's
//! file of the same kind, the narrower file needs the key too, unless the intent sets it there:
//! the file is the one RetroArch reads for that game, and without the key the core's value would
//! not reach it.

use std::path::Path;

use super::game_scope;
use super::names::{self, Kind, Logical, Named};
use super::refuse::{self, Level};
use crate::adapters::{AdapterError, Mirrored, Run};
use crate::intent::NativeEntry;

fn named(file: &str) -> Option<Named> {
    match names::parse(file) {
        Ok(Logical::Named(named)) if named.kind != Kind::Cfg => Some(named),
        _ => None,
    }
}

/// The global entries of a core's options or remaps, carried into each folder's file of the same
/// kind that the entries name, unless they set the key there.
pub(super) fn core_wide_into_folders(entries: &[NativeEntry]) -> Mirrored {
    let mut carried: Vec<NativeEntry> = Vec::new();
    let folders: Vec<(&str, Named)> = distinct_files(entries)
        .filter_map(|file| Some((file, named(file)?)))
        .filter(|(_, named)| named.folder.is_some())
        .collect();
    for entry in entries {
        let Some(wide) = named(&entry.key.file).filter(|n| n.folder.is_none()) else {
            continue;
        };
        for (file, folder) in &folders {
            if folder.core != wide.core || folder.kind != wide.kind {
                continue;
            }
            let held = |list: &[NativeEntry]| {
                list.iter()
                    .any(|e| e.key.file == *file && e.key.key == entry.key.key)
            };
            if !held(entries) && !held(&carried) {
                let mut copy = entry.clone();
                (*file).clone_into(&mut copy.key.file);
                carried.push(copy);
            }
        }
    }
    Mirrored {
        entries: carried,
        warnings: Vec::new(),
    }
}

fn distinct_files(entries: &[NativeEntry]) -> impl Iterator<Item = &str> {
    let mut seen: Vec<&str> = Vec::new();
    entries.iter().filter_map(move |e| {
        let file = e.key.file.as_str();
        if seen.contains(&file) {
            None
        } else {
            seen.push(file);
            Some(file)
        }
    })
}

/// The global entries of a core's options or remaps that game `game` takes into its own file of
/// that kind, which `own` names: the ones the game does not set itself.
pub(super) fn core_wide_into_game(
    global: &[NativeEntry],
    game: &str,
    own: &[&NativeEntry],
) -> Mirrored {
    let mut files: Vec<&str> = Vec::new();
    for entry in own {
        let file = entry.key.file.as_str();
        if !files.contains(&file) && named(file).is_some_and(|n| n.folder.is_none()) {
            files.push(file);
        }
    }
    let entries = global
        .iter()
        .filter(|g| files.contains(&g.key.file.as_str()))
        .filter(|g| {
            !own.iter()
                .any(|e| e.key.file == g.key.file && e.key.key == g.key.key)
        })
        .map(|g| {
            let mut entry = g.clone();
            entry.scope = game_scope(game);
            entry
        })
        .collect();
    Mirrored {
        entries,
        warnings: Vec::new(),
    }
}

/// What a file under the config folder is, from where it is: its kind, and the level it is at.
pub(super) fn classify(path: &Path) -> Option<(Kind, Level, String)> {
    let kind = match path.extension()?.to_str()? {
        "cfg" => Kind::Cfg,
        "opt" => Kind::Opt,
        "rmp" => Kind::Rmp,
        _ => return None,
    };
    let stem = path.file_stem()?.to_str()?;
    let core = path.parent()?.file_name()?.to_str()?;
    let level = if stem == core {
        Level::Core
    } else {
        Level::Narrower
    };
    Some((kind, level, format!("{core}/{stem}.{}", kind.extension())))
}

/// Refuses a run that writes a file the `retroarch.cfg` it leaves would make RetroArch ignore.
/// An entry of the same run that sets the switch right is in that `retroarch.cfg`, so it counts.
pub(super) fn ignored_files(target: &str, cfg: &Path, run: &Run<'_>) -> Result<(), AdapterError> {
    let config = run.text(cfg);
    let refuse = |file: String, reason: String| AdapterError::FileRefused {
        target: target.to_owned(),
        file,
        reason,
    };
    for file in run.own.iter().filter(|file| file.path != cfg) {
        let Some((kind, level, label)) = classify(&file.path) else {
            continue;
        };
        if let Some(reason) = refuse::ignored(&config, kind, level) {
            return Err(refuse(label, reason));
        }
    }
    for (game, files) in run.games {
        for file in &files.settings {
            let Some((kind, _, label)) = classify(&file.path) else {
                continue;
            };
            if let Some(reason) = refuse::ignored(&config, kind, Level::Narrower) {
                return Err(refuse(label, format!("for game `{game}`: {reason}")));
            }
        }
    }
    Ok(())
}
