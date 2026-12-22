//! The pad ids of Eden's configs.
//!
//! `qt-config.ini` keeps player N's inputs as `player_<N>_<input>` in `[Controls]`, and a saved
//! profile (`input/<name>.ini`) the same without the player. An input that is a pad's is a
//! parameter pack of `engine:sdl`, a `guid` and a `port`; one pad is named in every button, so
//! it is one binding of its player, counted by how many inputs hold it.

use crate::adapters::bindings::{
    Occurrence, controls, guid_from_hex, read_all, sdl_pad, stage, with_pad,
};
use crate::adapters::{AdapterError, BindingFix, Bindings, Install, StagedFile, StoredId};

use super::installs::CONFIG;

/// The files of `install` that hold pad ids: the config, and each saved profile.
fn files(install: &Install) -> Vec<(std::path::PathBuf, bool)> {
    install
        .files
        .iter()
        .filter_map(|(name, path)| {
            if name == CONFIG {
                Some((path.clone(), true))
            } else {
                name.starts_with("input/").then(|| (path.clone(), false))
            }
        })
        .collect()
}

pub(super) fn read(install: &Install) -> Bindings {
    let mut all = Bindings::default();
    for (path, active) in files(install) {
        let found = read_all(std::slice::from_ref(&path), &|bytes| {
            Ok(scan(bytes, active))
        });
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
    for (path, active) in files(install) {
        let mine: Vec<BindingFix> = fixes
            .iter()
            .filter(|fix| fix.binding.file == path)
            .cloned()
            .collect();
        if !mine.is_empty() {
            staged.extend(stage(
                target,
                &mine,
                &|bytes| Ok(scan(bytes, active)),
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

fn scan(bytes: &[u8], active: bool) -> Vec<Occurrence> {
    let mut found = Vec::new();
    for entry in controls(bytes) {
        let slot = if active {
            match player_of(&entry.key) {
                Some(player) => Some(player),
                None => continue,
            }
        } else {
            None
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
            spans: vec![entry.value],
        });
    }
    found
}
