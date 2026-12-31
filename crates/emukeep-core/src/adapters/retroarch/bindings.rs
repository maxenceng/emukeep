//! The pad positions of RetroArch's `retroarch.cfg`.
//!
//! Player N's pad is `input_player<N>_joypad_index`, the position among the pads the joypad
//! driver lists, `-1` for none. Only the players up to `input_max_users` (16 when it is not set)
//! are read, as RetroArch reads them, and a repeated key keeps its last line. A position names no
//! pad, so it is listed to be checked and nothing is rewritten.

use super::names::CONFIG;
use crate::adapters::bindings::{Occurrence, lines, read_all, unquoted};
use crate::adapters::{Bindings, Install, StoredId};

/// The most players RetroArch has.
const MAX_USERS: usize = 16;

pub(super) fn read(install: &Install) -> Bindings {
    install
        .files
        .get(CONFIG)
        .map_or_else(Bindings::default, |path: &std::path::PathBuf| {
            read_all(std::slice::from_ref(path), &|bytes| Ok(scan(bytes)))
        })
}

fn scan(bytes: &[u8]) -> Vec<Occurrence> {
    let mut max_users = MAX_USERS;
    let mut indexes: Vec<(usize, usize)> = Vec::new();
    for line in lines(bytes) {
        let value = &bytes[unquoted(bytes, line.value)];
        let Some(text) = std::str::from_utf8(value).ok().map(str::trim) else {
            continue;
        };
        if line.key == "input_max_users" {
            max_users = text.parse().unwrap_or(max_users);
        } else if let Some(player) = line
            .key
            .strip_prefix("input_player")
            .and_then(|rest| rest.strip_suffix("_joypad_index"))
            .and_then(|number| number.parse::<usize>().ok())
        {
            indexes.retain(|(earlier, _)| *earlier != player);
            // `-1` is no pad, and a text that is no number names none either.
            if let Ok(index) = text.parse::<usize>() {
                indexes.push((player, index));
            }
        }
    }
    indexes
        .into_iter()
        .filter(|(player, _)| (1..=max_users).contains(player))
        .map(|(player, index)| Occurrence {
            place: format!("input_player{player}_joypad_index"),
            slot: Some(player - 1),
            id: StoredId::Index(index),
            written: index.to_string(),
            spans: Vec::new(),
            unplugged: false,
        })
        .collect()
}
