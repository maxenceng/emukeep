//! The native keys Ryubing's semantic entries own. A display profile owns the resolution it has a
//! target for (`res_scale`, with `res_scale_custom` for a fraction), the aspect it sets and the
//! docked flag it sets; a `switch` layout owns the pad lists (`input_config`,
//! `player_input_assignments`, with every key of their items) and a game's
//! `use_input_global_config`, which says whether the game's file takes the pads of the global one
//! (`AppHost`). A global or profile-scoped native entry on one of them next to a semantic entry is
//! refused at load; a per-game entry is not, it wins. Turning a profile or a layout into values is
//! not done here.

use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, schema};

/// The players Ryubing has a pad for (`PlayerIndex`: eight and the handheld one), and so the most
/// items a pad list or a player's devices are taken to hold.
const PLAYERS: std::ops::Range<u8> = 0..9;

/// The pad lists, each key of their items, and whether a game takes the global ones.
fn pads() -> Vec<NativeKey> {
    let mut keys = [
        "input_config",
        "player_input_assignments",
        "use_input_global_config",
    ]
    .map(|name| NativeKey::new(CONFIG, None, name))
    .to_vec();
    for (section, name) in schema::pad_keys() {
        for player in PLAYERS {
            let item = section.replacen('*', &player.to_string(), 1);
            if item.contains('*') {
                keys.extend(PLAYERS.map(|device| {
                    let device = item.replacen('*', &device.to_string(), 1);
                    NativeKey::new(CONFIG, Some(&device), name)
                }));
            } else {
                keys.push(NativeKey::new(CONFIG, Some(&item), name));
            }
        }
    }
    keys
}

pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    let key = |name: &str| NativeKey::new(CONFIG, None, name);
    match entry {
        SemanticEntry::Hotkeys(_) => Vec::new(),
        SemanticEntry::Profile(profile) => {
            let mut keys = Vec::new();
            if profile.target.is_some() {
                keys.extend([key("res_scale"), key("res_scale_custom")]);
            }
            if profile.aspect.is_some() {
                keys.push(key("aspect_ratio"));
            }
            // Unset, the docked flag follows the device, and the Switch layouts follow it too:
            // every profile owns it.
            keys.push(key("docked_mode"));
            keys
        }
        SemanticEntry::Layout(layout) if layout.system == "switch" => pads(),
        SemanticEntry::Layout(_) => Vec::new(),
    }
}
