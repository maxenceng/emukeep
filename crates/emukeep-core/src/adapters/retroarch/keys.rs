use crate::intent::{NativeKey, SemanticEntry};

use super::names::CONFIG;

const RESOLUTION: &[(&str, &[&str])] = &[
    ("Beetle PSX HW", &["beetle_psx_hw_internal_resolution"]),
    ("SwanStation", &["swanstation_GPU_ResolutionScale"]),
    ("Flycast", &["reicast_internal_resolution"]),
    (
        "Mupen64Plus-Next",
        &[
            "mupen64plus-43screensize",
            "mupen64plus-169screensize",
            "mupen64plus-parallel-rdp-upscaling",
        ],
    ),
    ("melonDS", &["melonds_opengl_resolution"]),
    ("melonDS DS", &["melonds_opengl_resolution"]),
];

pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    let profile = match entry {
        SemanticEntry::Profile(profile) => profile,
        SemanticEntry::Hotkeys(_) => {
            return super::layout::hotkey_keys()
                .iter()
                .map(|key| NativeKey::new(CONFIG, None, key))
                .collect();
        }
        SemanticEntry::Layout(layout) if layout.system == super::layout::SYSTEM => {
            return (1..=super::layout::players())
                .flat_map(super::layout::player_keys)
                .map(|key| NativeKey::new(CONFIG, None, &key))
                .collect();
        }
        SemanticEntry::Layout(_) => return Vec::new(),
    };
    let mut keys = Vec::new();
    if profile.aspect.is_some() {
        keys.push(NativeKey::new(CONFIG, None, "aspect_ratio_index"));
    }
    if profile.target.is_some() {
        for (core, options) in RESOLUTION {
            keys.extend(
                options
                    .iter()
                    .map(|option| NativeKey::new(&format!("{core}.opt"), None, option)),
            );
        }
    }
    keys
}
