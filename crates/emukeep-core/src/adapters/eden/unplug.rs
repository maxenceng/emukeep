use std::path::Path;

use super::layout::BUTTONS;
use super::{CONFIG, GAME_FILE};
use crate::adapters::AdapterError;
use crate::adapters::adapter::{GameFiles, OpenFile, Pins};
use crate::adapters::codec::{self, Format};
use crate::adapters::player_slot;
use crate::intent::{NativeKey, Value};

pub(super) fn config(file: &mut OpenFile, slot: usize) -> Result<bool, AdapterError> {
    let connected = held(file, &format!("player_{slot}_connected"))?;
    if connected != Some(Value::Boolean(true)) || !binds_a_pad(file, &format!("player_{slot}_"))? {
        return Ok(false);
    }
    let key = format!("player_{slot}_connected");
    player_slot::put(file, "Controls", &key, Value::Boolean(false))?;
    Ok(true)
}

pub(super) fn is_pinned_in_game(pins: &Pins, slot: usize) -> bool {
    pins.has(GAME_FILE, "Controls", &format!("player_{slot}_connected"))
}

pub(super) fn unplug_in_game(file: &mut OpenFile, slot: usize) -> Result<(), AdapterError> {
    player_slot::remove(file, "Controls", &format!("player_{slot}_connected"))
}

pub(super) fn plug_in_game(file: &mut OpenFile, slot: usize) -> Result<(), AdapterError> {
    let key = format!("player_{slot}_connected");
    if slot == 0 || held_in_game(file, &key)?.is_some() {
        return Ok(());
    }
    player_slot::put(file, "Controls", &key, Value::Boolean(true))
}

fn held_in_game(file: &OpenFile, key: &str) -> Result<Option<Value>, AdapterError> {
    let codec = codec::open(Format::QtIni, CONFIG, file.codec.render())?;
    Ok(codec.get(&NativeKey::new(CONFIG, Some("Controls"), key))?)
}

pub(super) fn game_profile(file: &OpenFile, slot: usize) -> Result<Option<String>, AdapterError> {
    let get = |key: &str| held_in_game(file, key);
    if get(&format!("player_{slot}_connected"))? != Some(Value::Boolean(true)) {
        return Ok(None);
    }
    Ok(match get(&format!("player_{slot}_profile_name"))? {
        Some(Value::String(name)) if !name.is_empty() && !name.contains('/') => Some(name),
        _ => None,
    })
}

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

const KEYBOARD_DEFAULTS: [(&str, u32); 17] = [
    ("button_a", 67),
    ("button_b", 88),
    ("button_x", 86),
    ("button_y", 90),
    ("button_lstick", 70),
    ("button_rstick", 71),
    ("button_l", 81),
    ("button_r", 69),
    ("button_zl", 82),
    ("button_zr", 84),
    ("button_plus", 77),
    ("button_minus", 78),
    ("button_dleft", 0x0100_0012),
    ("button_dup", 0x0100_0013),
    ("button_dright", 0x0100_0014),
    ("button_ddown", 0x0100_0015),
    ("button_home", 0),
];

const STICK_DEFAULTS: [(&str, [u32; 4]); 2] =
    [("lstick", [87, 83, 65, 68]), ("rstick", [73, 75, 74, 76])];

const ON_EVERY_PAD: [&str; 2] = ["button_a", "button_b"];

fn binds_a_pad(file: &OpenFile, prefix: &str) -> Result<bool, AdapterError> {
    let keys = BUTTONS
        .iter()
        .map(|(_, key)| *key)
        .chain(["lstick", "rstick"]);
    let mut on_a_pad = Vec::new();
    for key in keys {
        match held(file, &format!("{prefix}{key}"))? {
            Some(Value::String(pack)) if is_a_pads(&pack) => on_a_pad.push(key),
            Some(Value::String(pack))
                if pack.contains("engine:") && !is_keyboard_default(key, &pack) =>
            {
                return Ok(false);
            }
            _ => {}
        }
    }
    Ok(ON_EVERY_PAD.iter().all(|key| on_a_pad.contains(key)))
}

fn is_a_pads(pack: &str) -> bool {
    let parts: Vec<&str> = pack.split(',').collect();
    parts.contains(&"engine:sdl")
        || (parts.contains(&"engine:analog_from_button")
            && ["up:", "down:", "left:", "right:"].iter().all(|direction| {
                parts
                    .iter()
                    .any(|part| part.starts_with(direction) && part.contains("engine$0sdl"))
            }))
}

fn is_keyboard_default(key: &str, pack: &str) -> bool {
    let parts: Vec<&str> = pack.split(',').collect();
    if let Some((_, code)) = KEYBOARD_DEFAULTS.iter().find(|(name, _)| *name == key) {
        return parts.contains(&"engine:keyboard") && parts.contains(&&*format!("code:{code}"));
    }
    STICK_DEFAULTS
        .iter()
        .find(|(name, _)| *name == key)
        .is_some_and(|(_, codes)| {
            parts.contains(&"engine:analog_from_button")
                && ["up", "down", "left", "right"]
                    .iter()
                    .zip(codes)
                    .all(|(direction, code)| {
                        let start = format!("{direction}:engine$0keyboard$1code$0{code}$1");
                        parts.iter().any(|part| part.starts_with(&start))
                    })
        })
}

fn held(file: &OpenFile, key: &str) -> Result<Option<Value>, AdapterError> {
    Ok(file
        .codec
        .get(&player_slot::key_of(file, Some("Controls"), key))?)
}
