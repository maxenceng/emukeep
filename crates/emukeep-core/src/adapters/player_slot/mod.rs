//! What every adapter that renders a layout shares: the players of a plan as players, the SDL
//! source an element is, and a file of the target opened for editing in the run.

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

/// One player of a plan, with the pad that serves them.
pub(super) struct PlayerSlot<'a> {
    /// Zero for player 1.
    pub slot: usize,
    pub pad: Option<&'a ConnectedFacts>,
    /// Whether the player is the Switch's handheld mode, which the plan decides.
    pub handheld: bool,
    /// The pads of the plan that serve the player: one, or a left and a right Joy-Con.
    pub members: &'a [usize],
    pub player: &'a PlayerPlan,
}

impl<'a> PlayerSlot<'a> {
    /// The number SDL lists the pad under, which PCSX2 and DuckStation bind by; the player's slot
    /// when no pad is known, which binds the nth pad that appears.
    pub fn sdl_index(&self) -> usize {
        self.pad.map_or(self.slot, |pad| pad.order)
    }

    /// The layout of `system` every game gets, when the plan has one.
    pub fn layout(&self, system: &str) -> Option<&'a ResolvedLayout> {
        Some(&self.player.systems.get(system)?.global)
    }

    /// The layout game `id` gets when it differs from the system's.
    pub fn game_layout(&self, system: &str, id: &str) -> Option<&'a ResolvedLayout> {
        self.player.systems.get(system)?.games.get(id)
    }
}

/// The players of `plan` in order.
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

/// The slots to unplug for `system`: the ones no pad fills, when some player has a layout of it.
pub(super) fn absent<'a>(plan: &'a LayoutPlan, system: &str) -> &'a [usize] {
    let named = players(plan)
        .iter()
        .any(|player| player.layout(system).is_some());
    if named { &plan.absent } else { &[] }
}

/// [`absent`] in the files of game `id`, when the game has a layout of its own.
pub(super) fn absent_in_game<'a>(plan: &'a LayoutPlan, system: &str, id: &str) -> &'a [usize] {
    let own = players(plan)
        .iter()
        .any(|player| player.game_layout(system, id).is_some());
    if own { &plan.absent } else { &[] }
}

/// Unplugs each of `slots` of `system` with `unplug`, which says whether it did. Returns the
/// players unplugged, and a warning for each that could not be judged: an absent player's own
/// state never keeps the players who have a pad from being written.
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

/// The file at `path` among `files`, opened from the disk and added when the run has not staged
/// it; a file that is not there is an empty one, which is created when saved.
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

/// [`own`] for a game's files: among its settings and the files beside them.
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

/// `path` read and opened, empty when it is not there.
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

/// The key `key` of `section` in `file`, named by the file's own name.
pub(super) fn key_of(file: &OpenFile, section: Option<&str>, key: &str) -> NativeKey {
    let name = file
        .path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    NativeKey::new(&name, section, key)
}

/// The text of a value an INI file holds, as the file spells it.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Integer(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Boolean(b) => b.to_string(),
    }
}

/// Makes `key` of `section` hold `ours`, one per line, after the lines it holds that `keep`
/// says to keep, in the order they were. A key that holds that already changes no byte.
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

/// Sets `key` of `section` to `value`.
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

/// Removes `key` of `section`, when the file has it.
pub(super) fn remove(file: &mut OpenFile, section: &str, key: &str) -> Result<(), AdapterError> {
    let at = key_of(file, Some(section), key);
    file.codec.unset(&at)?;
    Ok(())
}

/// Sets `key` of `section` to `value`, or removes it for `None`.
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

/// Sets the key `key` that is above any section to `value`.
pub(super) fn put_top(file: &mut OpenFile, key: &str, value: Value) -> Result<(), AdapterError> {
    let at = key_of(file, None, key);
    file.codec.set(&at, &value)?;
    Ok(())
}

/// The id `adapter` writes for the pad of `player` in `install`, in the form its version writes;
/// `None` when the player has no pad or the install writes none for it.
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

/// The file at `path` among the game's settings files, opened with `open` and added when the
/// run has not staged it: for a target whose settings file has a codec of its own.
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
