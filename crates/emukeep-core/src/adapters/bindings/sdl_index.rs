//! A pad named by its position, as PCSX2 and DuckStation write it: `SDL-<index>/<button>`.
//!
//! The index is the pad's place among the connected ones and no more, so it can be checked for a
//! pad connected there and never rewritten: the bindings are listed with no byte to change.

use super::StoredId;
use super::ini::lines;
use super::scan::Occurrence;

/// The pad positions the `[Pad1]` to `[Pad8]` sections of an INI use: of the active config, each
/// section is a player's, and in a saved profile none is.
pub(crate) fn scan(bytes: &[u8], active: bool) -> Vec<Occurrence> {
    let mut found = Vec::new();
    for line in lines(bytes) {
        let section = line.section.to_ascii_lowercase();
        let Some(Ok(player @ 1..=8)) = section.strip_prefix("pad").map(str::parse::<usize>) else {
            continue;
        };
        let value = String::from_utf8_lossy(&bytes[line.value.clone()]).into_owned();
        for token in value.split('&') {
            let Some(index) = index_of(token.trim()) else {
                continue;
            };
            found.push(Occurrence {
                place: format!("[{}]", line.section),
                slot: active.then_some(player - 1),
                id: StoredId::Index(index),
                written: format!("SDL-{index}"),
                spans: Vec::new(),
                unplugged: false,
            });
        }
    }
    found
}

/// The index of an `SDL-<index>/<button>` binding.
fn index_of(token: &str) -> Option<usize> {
    let (device, _) = token.strip_prefix("SDL-")?.split_once('/')?;
    device.parse().ok()
}

/// The bindings of `install`: its config (`config`, the logical file) is the active one, and each
/// `inputprofiles/` file a saved profile.
pub(crate) fn read(install: &crate::adapters::Install, config: &str) -> super::Bindings {
    let mut all = super::Bindings::default();
    for (name, path) in &install.files {
        let active = name == config;
        if !active && !name.starts_with("inputprofiles/") {
            continue;
        }
        let found = super::read_all(std::slice::from_ref(path), &|bytes| Ok(scan(bytes, active)));
        all.found.extend(found.found);
        all.unreadable.extend(found.unreadable);
    }
    all
}
