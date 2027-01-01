use std::path::Path;

use super::game_scope;
use super::names::{self, Kind, Logical, Named};
use super::refuse::{self, Configs, Level};
use crate::adapters::{AdapterError, Mirrored, Run};
use crate::intent::NativeEntry;

fn named(file: &str) -> Option<Named> {
    match names::parse(file) {
        Ok(Logical::Named(named)) if named.kind != Kind::Cfg => Some(named),
        _ => None,
    }
}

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

pub(super) fn ignored_files(
    target: &str,
    config: &Path,
    main: &str,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    let refuse = |file: String, reason: String| AdapterError::FileRefused {
        target: target.to_owned(),
        file,
        reason,
    };
    let configs = |core: &str, narrower: Option<&str>| {
        Configs::of(config, core, narrower, main.to_owned(), |path| {
            run.text(path)
        })
    };
    for file in distinct_files(run.entries) {
        let Ok(Logical::Named(named)) = names::parse(file) else {
            continue;
        };
        let level = match named.folder {
            None => Level::Core,
            Some(_) => Level::Narrower,
        };
        let configs = configs(&named.core, named.folder.as_deref());
        if let Some(reason) = refuse::ignored(&configs, named.kind, level) {
            return Err(refuse(file.to_owned(), reason));
        }
    }
    for (game, files) in run.games {
        for file in &files.settings {
            let Some((kind, core, label)) = game_file(&file.path) else {
                continue;
            };
            let configs = configs(core, Some(game));
            if let Some(reason) = refuse::ignored(&configs, kind, Level::Narrower) {
                return Err(refuse(label, format!("for game `{game}`: {reason}")));
            }
        }
    }
    Ok(())
}

fn game_file(path: &Path) -> Option<(Kind, &str, String)> {
    let kind = Kind::of(path.extension()?.to_str()?)?;
    let core = path.parent()?.file_name()?.to_str()?;
    let name = path.file_name()?.to_str()?;
    Some((kind, core, format!("{core}/{name}")))
}
