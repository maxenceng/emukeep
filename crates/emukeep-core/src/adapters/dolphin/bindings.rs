//! The pad ids of Dolphin's pad configs.
//!
//! `GCPadNew.ini` holds `[GCPad1]` to `[GCPad4]`, `WiimoteNew.ini` `[Wiimote1]` to `[Wiimote4]`,
//! and each saved profile (`Profiles/**/*.ini`) a `[Profile]`; each has a `Device`, which for an
//! SDL pad is `SDL/<index>/<name>`: the pad's SDL name, and the index among the connected pads
//! of that name. Dolphin's reader ignores case in a section and a key, and a repeated key keeps
//! its last value, so this does too.

use std::path::{Path, PathBuf};

use super::plugging::Socket;
use crate::adapters::bindings::{Occurrence, entries, lines, read_all, stage};
use crate::adapters::codec::Format;
use crate::adapters::player_slot;
use crate::adapters::{
    AdapterError, BindingFix, Bindings, Install, StagedFile, StoredBinding, StoredId, Unreadable,
};

const PAD_CONFIGS: [(&str, &str); 2] = [("GCPadNew.ini", "gcpad"), ("WiimoteNew.ini", "wiimote")];

/// The files of `install` that hold pad ids, each with whether it is an active config. A folder of
/// profiles that cannot be listed is one of the unreadable.
fn files(install: &Install) -> (Vec<(PathBuf, Option<&'static str>)>, Vec<Unreadable>) {
    let mut found = Vec::new();
    let mut config: Option<PathBuf> = None;
    for (name, prefix) in PAD_CONFIGS {
        if let Some(path) = install.files.get(name) {
            config = config.or_else(|| path.parent().map(Path::to_owned));
            found.push((path.clone(), Some(prefix)));
        }
    }
    let mut unreadable = Vec::new();
    if let Some(config) = config {
        let mut profiles = Vec::new();
        walk(&config.join("Profiles"), &mut profiles, &mut unreadable);
        profiles.sort();
        found.extend(profiles.into_iter().map(|path| (path, None)));
    }
    (found, unreadable)
}

/// Every `.ini` below `dir`, at any depth.
fn walk(dir: &Path, found: &mut Vec<PathBuf>, unreadable: &mut Vec<Unreadable>) {
    for path in entries(dir, unreadable) {
        if path.is_dir() {
            walk(&path, found, unreadable);
        } else if path.extension().is_some_and(|ext| ext == "ini") {
            found.push(path);
        }
    }
}

pub(super) fn read(install: &Install) -> Bindings {
    let (files, unreadable) = files(install);
    let mut all = Bindings {
        found: Vec::new(),
        unreadable,
    };
    for (path, prefix) in files {
        let found = read_all(std::slice::from_ref(&path), &|bytes| {
            Ok(scan(bytes, prefix))
        });
        all.found.extend(found.found);
        all.unreadable.extend(found.unreadable);
    }
    mark_unplugged(install, &mut all.found);
    all
}

/// Marks each binding of a player whose GameCube port or Wii Remote holds nothing. A file that
/// cannot be read marks none: its bindings are judged as plugged in.
fn mark_unplugged(install: &Install, found: &mut [StoredBinding]) {
    for (config, socket) in [
        ("GCPadNew.ini", Socket::port as fn(usize) -> Socket),
        ("WiimoteNew.ini", Socket::remote),
    ] {
        let Some(path) = install.files.get(config) else {
            continue;
        };
        for binding in found.iter_mut().filter(|binding| binding.file == *path) {
            let Some(socket) = binding.slot.map(socket) else {
                continue;
            };
            binding.unplugged = install.files.get(socket.file).is_some_and(|path| {
                player_slot::open("dolphin", socket.file, path, Format::Ini)
                    .is_ok_and(|file| socket.is_empty(&file).is_ok_and(|empty| empty))
            });
        }
    }
}

pub(super) fn stage_fixes(
    target: &str,
    install: &Install,
    fixes: &[BindingFix],
) -> Result<Vec<StagedFile>, AdapterError> {
    let mut staged = Vec::new();
    for (path, prefix) in files(install).0 {
        let mine: Vec<BindingFix> = fixes
            .iter()
            .filter(|fix| fix.binding.file == path)
            .cloned()
            .collect();
        if !mine.is_empty() {
            staged.extend(stage(
                target,
                &mine,
                &|bytes| Ok(scan(bytes, prefix)),
                &|_, new| Some(new.to_owned()),
            )?);
        }
    }
    Ok(staged)
}

/// The devices of a file: those of `prefix`'s sections, 1 to 4, when it is a pad config, and the
/// `[Profile]` section when it is a saved profile.
fn scan(bytes: &[u8], prefix: Option<&str>) -> Vec<Occurrence> {
    let mut found: Vec<Occurrence> = Vec::new();
    for line in lines(bytes) {
        if !line.key.eq_ignore_ascii_case("Device") {
            continue;
        }
        let section = line.section.to_ascii_lowercase();
        let slot = match prefix {
            Some(prefix) => match section.strip_prefix(prefix).map(str::parse::<usize>) {
                Some(Ok(player @ 1..=4)) => Some(player - 1),
                _ => continue,
            },
            None if section == "profile" => None,
            None => continue,
        };
        let text = String::from_utf8_lossy(&bytes[line.value.clone()]).into_owned();
        if text.is_empty() {
            continue;
        }
        let occurrence = Occurrence {
            place: format!("[{}] Device", line.section),
            slot,
            id: id_of(&text),
            written: text,
            spans: vec![line.value],
            unplugged: false,
        };
        // The last device of a section is the one Dolphin keeps.
        found.retain(|earlier| {
            !(earlier.slot == occurrence.slot
                && earlier.place.eq_ignore_ascii_case(&occurrence.place))
        });
        found.push(occurrence);
    }
    found
}

/// What a `Device` names: `SDL/<index>/<name>` is an SDL pad by name.
fn id_of(text: &str) -> StoredId {
    let mut parts = text.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("SDL"), Some(index), Some(name))
            if !name.is_empty() && index.bytes().all(|b| b.is_ascii_digit()) =>
        {
            StoredId::Name(name.to_owned())
        }
        (Some("SDL"), _, _) => StoredId::Opaque(format!("`{text}` is not `SDL/<index>/<name>`")),
        (Some(backend), _, _) => StoredId::Opaque(format!(
            "a device of the `{backend}` input backend, not an SDL pad"
        )),
        _ => StoredId::Opaque(format!("`{text}` names no input backend")),
    }
}
