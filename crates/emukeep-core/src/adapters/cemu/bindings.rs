//! The pad ids of Cemu's controller profiles.
//!
//! A profile is `controllerProfiles/controller<N>.xml`, the controller of player N+1, or a saved
//! one with any other name. Each `<controller>` in it names an `<api>` and, for SDL's, a `<uuid>`
//! of the form `<index>_<GUID>`: the GUID is SDL's own text (`SDL_GUIDToString`, CRC included)
//! and the index counts the connected pads of that GUID before it. Cemu compares the text, so
//! it is compared here the same way.

use std::ops::Range;
use std::path::PathBuf;

use super::installs::PROFILES;
use crate::adapters::bindings::{Occurrence, guid_from_hex, read_all, stage};
use crate::adapters::{AdapterError, BindingFix, Bindings, Install, StagedFile, StoredId};

/// The profiles of `install`, with the slot each is of.
fn files(install: &Install) -> Vec<(PathBuf, Option<usize>)> {
    install
        .files
        .iter()
        .filter_map(|(name, path)| {
            let file = name.strip_prefix(PROFILES)?.strip_prefix('/')?;
            Some((path.clone(), slot_of(file)))
        })
        .collect()
}

/// The player a profile file is of: `controller0.xml` is slot 0.
fn slot_of(file: &str) -> Option<usize> {
    file.strip_prefix("controller")?
        .strip_suffix(".xml")?
        .parse()
        .ok()
}

pub(super) fn read(install: &Install) -> Bindings {
    let files = files(install);
    let mut all = Bindings::default();
    for (path, slot) in files {
        let found = read_all(std::slice::from_ref(&path), &|bytes| Ok(scan(bytes, slot)));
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
    let slots = files(install);
    let mut staged = Vec::new();
    for (path, slot) in slots {
        let mine: Vec<BindingFix> = fixes
            .iter()
            .filter(|fix| fix.binding.file == path)
            .cloned()
            .collect();
        if !mine.is_empty() {
            staged.extend(stage(
                target,
                &mine,
                &|bytes| Ok(scan(bytes, slot)),
                &|_, new| Some(new.to_owned()),
            )?);
        }
    }
    Ok(staged)
}

fn scan(bytes: &[u8], slot: Option<usize>) -> Vec<Occurrence> {
    let mut found = Vec::new();
    let mut from = 0;
    let mut number = 0;
    while let Some(block) = element(bytes, from, b"controller") {
        number += 1;
        from = block.end;
        let inside = block.clone();
        let api = element(&bytes[..inside.end], inside.start, b"api");
        if api.is_none_or(|api| &bytes[api] != b"SDLController") {
            continue;
        }
        let Some(uuid) = element(&bytes[..inside.end], inside.start, b"uuid") else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes[uuid.clone()]).into_owned();
        found.push(Occurrence {
            place: format!("the uuid of controller {number}"),
            slot,
            id: id_of(&text),
            written: text,
            spans: vec![uuid],
            unplugged: false,
        });
    }
    found
}

/// What a `<uuid>`'s text names: `<index>_<32 hexadecimal digits>`.
fn id_of(text: &str) -> StoredId {
    text.split_once('_')
        .filter(|(index, _)| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|(_, guid)| guid_from_hex(guid))
        .map_or_else(
            || StoredId::Opaque(format!("`{text}` is not `<index>_<32 hexadecimal digits>`")),
            StoredId::Guid,
        )
}

/// The text between `<name>` and `</name>`, the first from `from` on.
fn element(bytes: &[u8], from: usize, name: &[u8]) -> Option<Range<usize>> {
    let open = [b"<", name, b">"].concat();
    let close = [b"</", name, b">"].concat();
    let start = from + find(&bytes[from..], &open)? + open.len();
    let end = start + find(&bytes[start..], &close)?;
    Some(start..end)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
