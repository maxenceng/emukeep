//! The pad ids of Eden's configs.
//!
//! `qt-config.ini` keeps player N's inputs as `player_<N>_<input>` in `[Controls]`, and a saved
//! profile (`input/<name>.ini`) the same without the player. An input that is a pad's is a
//! parameter pack of `engine:sdl`, a `guid` and a `port`; one pad is named in every button, so
//! it is one binding of its player, counted by how many inputs hold it.

use crate::adapters::bindings::{
    Occurrence, controls, guid_from_hex, read_all, sdl_pad, stage, with_pad,
};
use std::fs;

use crate::adapters::{
    AdapterError, BindingFix, Bindings, Install, StagedFile, StoredId, Unreadable,
};

use super::installs::CONFIG;

/// Whose pad ids a file holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `qt-config.ini`: each player's own inputs.
    Active,
    /// A game's `custom/<title id>.ini`: a player's inputs only when the game names a profile for
    /// that player. With none, Eden reads that player's global inputs instead
    /// (`QtConfig::ReadQtPlayerValues`).
    Game,
    /// A saved profile of `input/`: one player's inputs, with no player.
    Profile,
}

/// The files of `install` that hold pad ids: the config, each game's own, each saved profile. A
/// folder of games that cannot be listed is one of the unreadable.
fn files(install: &Install) -> (Vec<(std::path::PathBuf, Kind)>, Vec<Unreadable>) {
    let mut found: Vec<(std::path::PathBuf, Kind)> = install
        .files
        .iter()
        .filter_map(|(name, path)| {
            if name == CONFIG {
                Some((path.clone(), Kind::Active))
            } else {
                name.starts_with("input/")
                    .then(|| (path.clone(), Kind::Profile))
            }
        })
        .collect();
    let mut unreadable = Vec::new();
    let folder = install
        .files
        .get(CONFIG)
        .and_then(|config| config.parent())
        .map(|parent| parent.join("custom"));
    if let Some(folder) = folder {
        match fs::read_dir(&folder) {
            Ok(entries) => {
                let mut games: Vec<std::path::PathBuf> = entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|ext| ext == "ini"))
                    .collect();
                games.sort();
                found.extend(games.into_iter().map(|path| (path, Kind::Game)));
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(err) => unreadable.push(Unreadable {
                file: folder,
                reason: err.to_string(),
            }),
        }
    }
    (found, unreadable)
}

pub(super) fn read(install: &Install) -> Bindings {
    let (files, unreadable) = files(install);
    let mut all = Bindings {
        found: Vec::new(),
        unreadable,
    };
    for (path, kind) in files {
        let found = read_all(std::slice::from_ref(&path), &|bytes| Ok(scan(bytes, kind)));
        all.found.extend(found.found);
        all.unreadable.extend(found.unreadable);
    }
    all
}

pub(super) fn stage_fixes(
    target: &str,
    install: &Install,
    fixes: &[BindingFix],
) -> Result<Vec<StagedFile>, AdapterError> {
    let mut staged = Vec::new();
    for (path, kind) in files(install).0 {
        let mine: Vec<BindingFix> = fixes
            .iter()
            .filter(|fix| fix.binding.file == path)
            .cloned()
            .collect();
        if !mine.is_empty() {
            staged.extend(stage(
                target,
                &mine,
                &|bytes| Ok(scan(bytes, kind)),
                &|pack, new| with_pad(pack, new),
            )?);
        }
    }
    Ok(staged)
}

/// The player an input of the active config is of: `player_0_button_a` is player 0's.
fn player_of(key: &str) -> Option<usize> {
    let rest = key.strip_prefix("player_")?;
    let (number, _) = rest.split_once('_')?;
    number.parse().ok()
}

fn scan(bytes: &[u8], kind: Kind) -> Vec<Occurrence> {
    let entries = controls(bytes);
    // A game uses a player's own inputs only when it names a profile for the player.
    let own = |player: usize| {
        let name = format!("player_{player}_profile_name");
        entries
            .iter()
            .any(|entry| entry.key == name && !bytes[entry.value.clone()].is_empty())
    };
    let mut found = Vec::new();
    for entry in &entries {
        let slot = if kind == Kind::Profile {
            None
        } else {
            match player_of(&entry.key) {
                Some(player) if kind == Kind::Active || own(player) => Some(player),
                _ => continue,
            }
        };
        let pack = String::from_utf8_lossy(&bytes[entry.value.clone()]).into_owned();
        let Some((guid, port)) = sdl_pad(&pack) else {
            continue;
        };
        found.push(Occurrence {
            place: slot.map_or_else(
                || "[Controls]".to_owned(),
                |player| format!("[Controls] player_{player}"),
            ),
            slot,
            id: guid_from_hex(guid).map_or_else(
                || StoredId::Other(format!("`{guid}` is not a GUID of 32 hexadecimal digits")),
                StoredId::Guid,
            ),
            written: format!("guid:{guid},port:{port}"),
            spans: vec![entry.value.clone()],
        });
    }
    found
}
