pub(super) mod sdl_ini;
pub(super) mod sdl_unplug;
mod source;

use std::path::Path;

pub(super) use source::{Axis, Source, Stick};

use super::AdapterError;
use super::adapter::{Adapter, GameFiles, GlobalFiles, Install, OpenFile, Unplugged, read_file};
use super::bindings::PadFacts;
use super::codec::{self, Format};
use crate::intent::{NativeKey, Value};
use crate::layout::{ConnectedFacts, LayoutPlan, PlayerPlan, ResolvedLayout};

pub(super) struct PlayerSlot<'a> {
    pub slot: usize,
    pub pad: Option<&'a ConnectedFacts>,
    pub handheld: bool,
    pub members: &'a [usize],
    pub player: &'a PlayerPlan,
}

impl<'a> PlayerSlot<'a> {
    pub fn sdl_index(&self) -> usize {
        self.pad.map_or(self.slot, |pad| pad.order)
    }

    pub fn layout(&self, system: &str) -> Option<&'a ResolvedLayout> {
        Some(&self.player.systems.get(system)?.global)
    }

    pub fn game_layout(&self, system: &str, id: &str) -> Option<&'a ResolvedLayout> {
        self.player.systems.get(system)?.games.get(id)
    }
}

pub(super) fn players(plan: &LayoutPlan) -> Vec<PlayerSlot<'_>> {
    plan.players
        .iter()
        .map(|player| PlayerSlot {
            slot: player.slot,
            pad: player
                .pad
                .as_ref()
                .and_then(|pad| pad.members.first())
                .and_then(|first| plan.connected.get(*first)),
            handheld: player.handheld,
            members: player
                .pad
                .as_ref()
                .map_or(&[], |pad| pad.members.as_slice()),
            player,
        })
        .collect()
}

pub(super) fn absent<'a>(plan: &'a LayoutPlan, system: &str) -> &'a [usize] {
    let named = players(plan)
        .iter()
        .any(|player| player.layout(system).is_some());
    if named { &plan.absent } else { &[] }
}

pub(super) fn absent_in_game<'a>(plan: &'a LayoutPlan, system: &str, id: &str) -> &'a [usize] {
    let own = players(plan)
        .iter()
        .any(|player| player.game_layout(system, id).is_some());
    if own { &plan.absent } else { &[] }
}

pub(super) fn unplug_each(
    slots: &[usize],
    target: &str,
    system: &str,
    mut unplug: impl FnMut(usize) -> Result<bool, AdapterError>,
) -> (Vec<Unplugged>, Vec<String>) {
    let mut unplugged = Vec::new();
    let mut warnings = Vec::new();
    for &slot in slots {
        match unplug(slot) {
            Ok(true) => unplugged.push(Unplugged::new(slot, system)),
            Ok(false) => {}
            Err(err) => warnings.push(format!(
                "player {} of {target} is not unplugged: {err}",
                slot + 1
            )),
        }
    }
    (unplugged, warnings)
}

pub(super) fn own<'a>(
    files: &'a mut GlobalFiles,
    target: &str,
    logical: &str,
    path: &Path,
    format: Format,
) -> Result<&'a mut OpenFile, AdapterError> {
    let at = match files.own.iter().position(|file| file.path == path) {
        Some(at) => at,
        None => {
            files.own.push(open(target, logical, path, format)?);
            files.own.len() - 1
        }
    };
    Ok(&mut files.own[at])
}

pub(super) fn beside<'a>(
    files: &'a mut GameFiles,
    target: &str,
    logical: &str,
    path: &Path,
    format: Format,
) -> Result<&'a mut OpenFile, AdapterError> {
    if let Some(at) = files.settings.iter().position(|file| file.path == path) {
        return Ok(&mut files.settings[at]);
    }
    let at = match files.beside.iter().position(|file| file.path == path) {
        Some(at) => at,
        None => {
            files.beside.push(open(target, logical, path, format)?);
            files.beside.len() - 1
        }
    };
    Ok(&mut files.beside[at])
}

pub(super) fn open(
    target: &str,
    logical: &str,
    path: &Path,
    format: Format,
) -> Result<OpenFile, AdapterError> {
    let original = match read_file(target, logical, path) {
        Ok(text) => text,
        Err(AdapterError::NotFound { .. }) => String::new(),
        Err(err) => return Err(err),
    };
    let codec = codec::open(format, logical, &original)?;
    Ok(OpenFile {
        path: path.to_owned(),
        original,
        codec,
    })
}

pub(super) fn key_of(file: &OpenFile, section: Option<&str>, key: &str) -> NativeKey {
    let name = file
        .path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    NativeKey::new(&name, section, key)
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Integer(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Boolean(b) => b.to_string(),
    }
}

pub(super) fn bind(
    file: &mut OpenFile,
    section: &str,
    key: &str,
    ours: &[String],
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), AdapterError> {
    let at = key_of(file, Some(section), key);
    let held: Vec<String> = file.codec.get_all(&at)?.iter().map(text).collect();
    let mut wanted: Vec<String> = held.into_iter().filter(|line| keep(line)).collect();
    for line in ours {
        if !wanted.contains(line) {
            wanted.push(line.clone());
        }
    }
    let values: Vec<Value> = wanted.into_iter().map(Value::String).collect();
    file.codec.set_all(&at, &values)?;
    Ok(())
}

pub(super) fn put(
    file: &mut OpenFile,
    section: &str,
    key: &str,
    value: Value,
) -> Result<(), AdapterError> {
    let at = key_of(file, Some(section), key);
    file.codec.set(&at, &value)?;
    Ok(())
}

pub(super) fn remove(file: &mut OpenFile, section: &str, key: &str) -> Result<(), AdapterError> {
    let at = key_of(file, Some(section), key);
    file.codec.unset(&at)?;
    Ok(())
}

pub(super) fn put_or_remove(
    file: &mut OpenFile,
    section: &str,
    key: &str,
    value: Option<Value>,
) -> Result<(), AdapterError> {
    match value {
        Some(value) => put(file, section, key, value),
        None => remove(file, section, key),
    }
}

pub(super) fn put_top(file: &mut OpenFile, key: &str, value: Value) -> Result<(), AdapterError> {
    let at = key_of(file, None, key);
    file.codec.set(&at, &value)?;
    Ok(())
}

pub(super) fn pad_id(
    adapter: &dyn Adapter,
    install: &Install,
    plan: &LayoutPlan,
    player: &PlayerSlot<'_>,
) -> Option<String> {
    if player.members.is_empty() {
        return None;
    }
    let pads: Vec<PadFacts> = plan
        .connected
        .iter()
        .map(|pad| PadFacts {
            guid: pad.guid,
            name: pad.name.clone(),
        })
        .collect();
    adapter.written_id(install, &pads, player.members)
}

pub(super) fn settings_with<'a>(
    files: &'a mut GameFiles,
    path: &Path,
    open: impl FnOnce() -> Result<OpenFile, AdapterError>,
) -> Result<&'a mut OpenFile, AdapterError> {
    let at = match files.settings.iter().position(|file| file.path == path) {
        Some(at) => at,
        None => {
            files.settings.push(open()?);
            files.settings.len() - 1
        }
    };
    Ok(&mut files.settings[at])
}
