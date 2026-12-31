//! Unplugging an Eden player whose pad is gone: `player_N_connected=false`, when the player is
//! set to a pad.

use std::path::Path;

use super::CONFIG;
use super::layout::BUTTONS;
use crate::adapters::AdapterError;
use crate::adapters::adapter::{GameFiles, OpenFile};
use crate::adapters::codec::{self, Format};
use crate::adapters::player_slot;
use crate::intent::{NativeKey, Value};

/// Unplugs the player in `slot` of `qt-config.ini`, when it is plugged in and set to a pad.
/// Whether it was.
pub(super) fn config(file: &mut OpenFile, slot: usize) -> Result<bool, AdapterError> {
    // Eden reads a player above the first as unplugged when the key is missing or its default.
    let connected = held(file, &format!("player_{slot}_connected"))?;
    if connected != Some(Value::Boolean(true)) || !binds_a_pad(file, &format!("player_{slot}_"))? {
        return Ok(false);
    }
    set_off(file, slot)?;
    Ok(true)
}

/// Writes the player in `slot` as unplugged.
pub(super) fn set_off(file: &mut OpenFile, slot: usize) -> Result<(), AdapterError> {
    let key = format!("player_{slot}_connected");
    player_slot::put(file, "Controls", &key, Value::Boolean(false))
}

/// The input profile the player in `slot` selects in a game's file that says it is plugged in.
/// Eden reads a game's `connected` only for a player with a profile; the others it takes from
/// `qt-config.ini`.
pub(super) fn game_profile(file: &OpenFile, slot: usize) -> Result<Option<String>, AdapterError> {
    // Read as Eden reads a player's keys, which carry no `use_global`.
    let codec = codec::open(Format::QtIni, CONFIG, file.codec.render())?;
    let get = |key: &str| codec.get(&NativeKey::new(CONFIG, Some("Controls"), key));
    if get(&format!("player_{slot}_connected"))? != Some(Value::Boolean(true)) {
        return Ok(None);
    }
    Ok(match get(&format!("player_{slot}_profile_name"))? {
        Some(Value::String(name)) if !name.is_empty() && !name.contains('/') => Some(name),
        _ => None,
    })
}

/// Whether the input profile at `path` is a pad's, as the run leaves it.
pub(super) fn binds_a_pad_in(
    target: &str,
    files: &GameFiles,
    path: &Path,
) -> Result<bool, AdapterError> {
    match files.beside.iter().find(|file| file.path == path) {
        Some(file) => binds_a_pad(file, ""),
        None => binds_a_pad(
            &player_slot::open(target, "input profile", path, Format::QtIni)?,
            "",
        ),
    }
}

/// Whether the player is set to a pad and to nothing else: a button or stick the layout writes is
/// a pad's and none is another device's. A key at Eden's default reads as absent, so the keyboard
/// defaults Eden keeps on the keys a pad has no element for do not count, and neither do the keys
/// the layout never writes.
fn binds_a_pad(file: &OpenFile, prefix: &str) -> Result<bool, AdapterError> {
    let keys = BUTTONS
        .iter()
        .map(|(_, key)| *key)
        .chain(["lstick", "rstick"]);
    let mut pad = false;
    for key in keys {
        match held(file, &format!("{prefix}{key}"))? {
            Some(Value::String(pack)) if pack.split(',').any(|part| part == "engine:sdl") => {
                pad = true;
            }
            Some(Value::String(pack)) if pack.contains("engine:") => return Ok(false),
            _ => {}
        }
    }
    Ok(pad)
}

fn held(file: &OpenFile, key: &str) -> Result<Option<Value>, AdapterError> {
    Ok(file
        .codec
        .get(&player_slot::key_of(file, Some("Controls"), key))?)
}
