//! The pad ids of Ryubing's configs.
//!
//! An id is in up to five places: `input_config[].id` and `player_input_assignments[].devices[].id`
//! of the global `Config.json`, the same two of each game's own `Config.json` that has its own
//! input (`use_input_global_config` is not true: Ryubing reads a missing key as false), and the
//! `id` of a saved controller profile (`profiles/controller/*.json`). Only a gamepad's is a pad:
//! a keyboard's has another backend or type. The player of an entry is its `player_index`; a
//! profile has none.
//!
//! An id is `<index>-<GUID>`, or two of them joined by `_` for a pair of Joy-Cons used as one
//! pad. Only the text of the id is rewritten: its entry's `backend` is left as it is, which is
//! how `GamepadSDL3` is never written into a build that has none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::CONFIG;
use super::installs::Location;
use crate::adapters::bindings::{Occurrence, entries, read_all, stage};
use crate::adapters::codec::{self, Format, json_strings};
use crate::adapters::{AdapterError, BindingFix, Bindings, StagedFile, StoredId, Unreadable};
use crate::intent::{NativeKey, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Global,
    /// A game's own `Config.json`, whose input is read only when it has its own.
    Game,
    Profile,
}

/// The files that hold pad ids: the global config, each game's own, each saved controller profile.
/// A folder of games or profiles that cannot be listed is one of the unreadable.
fn files(location: &Location, global: &Path) -> (Vec<(PathBuf, Kind)>, Vec<Unreadable>) {
    let mut found = vec![(global.to_owned(), Kind::Global)];
    let mut unreadable = Vec::new();
    let games = entries(&location.games(), &mut unreadable)
        .into_iter()
        .map(|game| game.join(CONFIG))
        .filter(|path| path.is_file());
    found.extend(games.map(|path| (path, Kind::Game)));
    let profiles = entries(&location.profiles().join("controller"), &mut unreadable)
        .into_iter()
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "json"));
    found.extend(profiles.map(|path| (path, Kind::Profile)));
    (found, unreadable)
}

pub(super) fn read(location: &Location, global: &Path) -> Bindings {
    let (files, unreadable) = files(location, global);
    let mut all = Bindings {
        found: Vec::new(),
        unreadable,
    };
    for (path, kind) in files {
        let found = read_all(std::slice::from_ref(&path), &|bytes| scan(bytes, kind));
        all.found.extend(found.found);
        all.unreadable.extend(found.unreadable);
    }
    all
}

pub(super) fn stage_fixes(
    target: &str,
    location: &Location,
    global: &Path,
    fixes: &[BindingFix],
) -> Result<Vec<StagedFile>, AdapterError> {
    let mut staged = Vec::new();
    for (path, kind) in files(location, global).0 {
        let mine: Vec<BindingFix> = fixes
            .iter()
            .filter(|fix| fix.binding.file == path)
            .cloned()
            .collect();
        if !mine.is_empty() {
            staged.extend(stage(
                target,
                &mine,
                &|bytes| scan(bytes, kind),
                &|_, new| Some(format!("\"{new}\"")),
            )?);
        }
    }
    Ok(staged)
}

fn scan(bytes: &[u8], kind: Kind) -> Result<Vec<Occurrence>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())?;
    if kind == Kind::Game && !has_own_input(text)? {
        return Ok(Vec::new());
    }
    let strings = json_strings(CONFIG, text).map_err(|err| err.to_string())?;
    let by_path: BTreeMap<String, &str> = strings
        .iter()
        .map(|string| (string.path.join("/"), string.value.as_str()))
        .collect();
    let sibling = |path: &[String], name: &str| -> Option<&str> {
        let mut path = path.to_vec();
        *path.last_mut()? = name.to_owned();
        by_path.get(&path.join("/")).copied()
    };
    // The players with an item: the others are unplugged, whatever is assigned to them.
    let plugged: Vec<usize> = by_path
        .iter()
        .filter(|(path, _)| path.starts_with("input_config/") && path.ends_with("/player_index"))
        .filter_map(|(_, player)| slot_of(Some(player)))
        .collect();
    let mut found = Vec::new();
    for string in &strings {
        let path: Vec<&str> = string.path.iter().map(String::as_str).collect();
        let (place, slot) = match (kind, path.as_slice()) {
            (Kind::Profile, ["id"]) => {
                if !is_gamepad(sibling(&string.path, "backend")) {
                    continue;
                }
                ("id".to_owned(), None)
            }
            (Kind::Global | Kind::Game, ["input_config", n, "id"]) => {
                if !is_gamepad(sibling(&string.path, "backend")) {
                    continue;
                }
                let player = by_path.get(&format!("input_config/{n}/player_index"));
                (format!("input_config[{n}]"), slot_of(player.copied()))
            }
            (Kind::Global | Kind::Game, ["player_input_assignments", n, "devices", m, "id"]) => {
                if sibling(&string.path, "type") != Some("Controller") {
                    continue;
                }
                let player = by_path.get(&format!("player_input_assignments/{n}/player_index"));
                (
                    format!("player_input_assignments[{n}].devices[{m}]"),
                    slot_of(player.copied()),
                )
            }
            _ => continue,
        };
        found.push(Occurrence {
            place,
            slot,
            id: id_of(&string.value),
            written: string.value.clone(),
            spans: vec![string.span.clone()],
            unplugged: slot.is_some_and(|slot| !plugged.contains(&slot)),
        });
    }
    Ok(found)
}

/// Whether a game's file has its own input: Ryubing takes the global config's when
/// `use_input_global_config` is true, and a missing key reads as false.
fn has_own_input(text: &str) -> Result<bool, String> {
    let codec = codec::open(Format::Json, CONFIG, text).map_err(|err| err.to_string())?;
    let key = NativeKey::new(CONFIG, None, "use_input_global_config");
    Ok(codec.get(&key).map_err(|err| err.to_string())? != Some(Value::Boolean(true)))
}

fn is_gamepad(backend: Option<&str>) -> bool {
    backend.is_some_and(|backend| backend.starts_with("Gamepad"))
}

/// The player slot a `player_index` names: `Player1` is 0, and the handheld is the first
/// player's. `Auto` and `Unknown` name none, so a stale id there is not pointed at a pad.
fn slot_of(player: Option<&str>) -> Option<usize> {
    match player? {
        "Handheld" => Some(0),
        name => name
            .strip_prefix("Player")?
            .parse::<usize>()
            .ok()
            .filter(|number| (1..=8).contains(number))
            .map(|number| number - 1),
    }
}

/// What an id names: `<index>-<GUID>`, or two of them joined by `_` for a pair of Joy-Cons.
fn id_of(text: &str) -> StoredId {
    let single = |text: &str| guid_of(text).ok_or(());
    match text.split_once('_') {
        Some((left, right)) => match (single(left), single(right)) {
            (Ok(_), Ok(_)) => StoredId::JoyConPair,
            _ => StoredId::Opaque(format!("`{text}` is not two ids joined by `_`")),
        },
        None => guid_of(text).map_or_else(
            || StoredId::Opaque(format!("`{text}` is not `<index>-<GUID>`")),
            StoredId::Guid,
        ),
    }
}

/// The SDL GUID bytes of `<index>-<GUID>`, as far as the id holds them: `b2 b3` are zeroed in it.
/// The id lays them out `0000 b1b0 - b5b4 - b6b7 - b8b9 - b10..b15`.
fn guid_of(id: &str) -> Option<[u8; 16]> {
    let (index, guid) = id.split_once('-')?;
    if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let groups: Vec<&str> = guid.split('-').collect();
    let [first, second, third, fourth, fifth] = groups.as_slice() else {
        return None;
    };
    if [
        first.len(),
        second.len(),
        third.len(),
        fourth.len(),
        fifth.len(),
    ] != [8, 4, 4, 4, 12]
    {
        return None;
    }
    let hex = |text: &str| -> Option<Vec<u8>> {
        text.as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .collect()
    };
    let (first, second, third, fourth, fifth) = (
        hex(first)?,
        hex(second)?,
        hex(third)?,
        hex(fourth)?,
        hex(fifth)?,
    );
    let mut guid = [0u8; 16];
    // `0000 b1 b0`
    guid[1] = first[2];
    guid[0] = first[3];
    // `b5 b4`
    guid[5] = second[0];
    guid[4] = second[1];
    guid[6..8].copy_from_slice(&third);
    guid[8..10].copy_from_slice(&fourth);
    guid[10..16].copy_from_slice(&fifth);
    Some(guid)
}
