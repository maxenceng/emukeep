use crate::adapters::bindings::{
    Occurrence, controls, entries, guid_from_hex, read_all, sdl_pad, stage, with_pad,
};

use crate::adapters::{
    AdapterError, BindingFix, Bindings, Install, StagedFile, StoredId, Unreadable,
};

use super::installs::CONFIG;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Active,
    Game,
    Profile,
}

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
        let games = entries(&folder, &mut unreadable)
            .into_iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "ini"));
        found.extend(games.map(|path| (path, Kind::Game)));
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

pub(super) fn player_of(key: &str) -> Option<usize> {
    let rest = key.strip_prefix("player_")?;
    let (number, _) = rest.split_once('_')?;
    number.parse().ok()
}

fn scan(bytes: &[u8], kind: Kind) -> Vec<Occurrence> {
    let entries = controls(bytes);
    let own = |player: usize| {
        let name = format!("player_{player}_profile_name");
        entries
            .iter()
            .any(|entry| entry.key == name && !bytes[entry.value.clone()].is_empty())
    };
    let unplugged = |player: usize| {
        let name = format!("player_{player}_connected");
        entries
            .iter()
            .find(|entry| entry.key == name)
            .map_or(player != 0, |entry| &bytes[entry.value.clone()] != b"true")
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
                || StoredId::Opaque(format!("`{guid}` is not a GUID of 32 hexadecimal digits")),
                StoredId::Guid,
            ),
            written: format!("guid:{guid},port:{port}"),
            spans: vec![entry.value.clone()],
            unplugged: slot.is_some_and(unplugged),
        });
    }
    found
}
