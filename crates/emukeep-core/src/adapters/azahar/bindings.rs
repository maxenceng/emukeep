use crate::adapters::bindings::{
    Occurrence, controls, guid_from_hex, read_all, sdl_pad, stage, with_pad,
};
use crate::adapters::{AdapterError, BindingFix, Bindings, Install, StagedFile, StoredId};

use super::installs::CONFIG;

pub(super) fn read(install: &Install) -> Bindings {
    install
        .files
        .get(CONFIG)
        .map_or_else(Bindings::default, |path| {
            read_all(std::slice::from_ref(path), &|bytes| Ok(scan(bytes)))
        })
}

pub(super) fn stage_fixes(
    target: &str,
    fixes: &[BindingFix],
) -> Result<Vec<StagedFile>, AdapterError> {
    if fixes.is_empty() {
        return Ok(Vec::new());
    }
    stage(target, fixes, &|bytes| Ok(scan(bytes)), &|pack, new| {
        with_pad(pack, new)
    })
}

fn profile_of(key: &str) -> Option<usize> {
    let (number, _) = key.strip_prefix("profiles\\")?.split_once('\\')?;
    number.parse().ok()
}

fn scan(bytes: &[u8]) -> Vec<Occurrence> {
    let entries = controls(bytes);
    let active = entries
        .iter()
        .find(|entry| entry.key == "profile")
        .and_then(|entry| {
            std::str::from_utf8(&bytes[entry.value.clone()])
                .ok()?
                .parse()
                .ok()
        })
        .unwrap_or(0usize)
        + 1;
    let mut found = Vec::new();
    for entry in entries {
        let Some(profile) = profile_of(&entry.key) else {
            continue;
        };
        let pack = String::from_utf8_lossy(&bytes[entry.value.clone()]).into_owned();
        let Some((guid, port)) = sdl_pad(&pack) else {
            continue;
        };
        found.push(Occurrence {
            place: format!("[Controls] profiles\\{profile}"),
            slot: (profile == active).then_some(0),
            id: guid_from_hex(guid).map_or_else(
                || StoredId::Opaque(format!("`{guid}` is not a GUID of 32 hexadecimal digits")),
                StoredId::Guid,
            ),
            written: format!("guid:{guid},port:{port}"),
            spans: vec![entry.value],
            unplugged: false,
        });
    }
    found
}
