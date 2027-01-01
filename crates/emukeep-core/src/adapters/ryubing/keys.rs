use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, schema};

const PLAYERS: std::ops::Range<u8> = 0..9;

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
            keys.push(key("docked_mode"));
            keys
        }
        SemanticEntry::Layout(layout) if layout.system == "switch" => pads(),
        SemanticEntry::Layout(_) => Vec::new(),
    }
}
