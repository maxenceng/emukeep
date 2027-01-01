use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, GAME_FILE};

const BINDINGS: &[&str] = &[
    "button_a",
    "button_b",
    "button_x",
    "button_y",
    "button_up",
    "button_down",
    "button_left",
    "button_right",
    "button_l",
    "button_r",
    "button_start",
    "button_select",
    "button_debug",
    "button_gpio14",
    "button_zl",
    "button_zr",
    "button_home",
    "button_power",
    "circle_pad",
    "c_stick",
];

const PROFILES: std::ops::RangeInclusive<u8> = 1..=8;

pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => Vec::new(),
        SemanticEntry::Profile(profile) if profile.target.is_some() => [CONFIG, GAME_FILE]
            .iter()
            .map(|file| NativeKey::new(file, Some("Renderer"), "resolution_factor"))
            .collect(),
        SemanticEntry::Layout(layout) if layout.system == "3ds" => {
            let motion = layout.names_motion().then_some("motion_device");
            PROFILES
                .flat_map(|n| {
                    BINDINGS.iter().copied().chain(motion).map(move |key| {
                        NativeKey::new(CONFIG, Some("Controls"), &format!("profiles\\{n}\\{key}"))
                    })
                })
                .collect()
        }
        SemanticEntry::Profile(_) | SemanticEntry::Layout(_) => Vec::new(),
    }
}
