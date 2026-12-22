//! The native keys RetroArch's semantic entries own: what a display profile writes.
//!
//! A profile with an aspect owns `aspect_ratio_index` of `retroarch.cfg`. A profile with a
//! render target owns the resolution option of each core that has one, in the core's options
//! file. A global or profile-scoped native entry on one of them next to a profile that sets it
//! is refused at load, and a per-game one is not: it wins over the profile.
//!
//! The options are read from each core's source (`libretro_core_options.h` and where the core
//! reads the option), at the commits named here: Beetle PSX HW (`beetle-psx-libretro`
//! `fe45fdf94b`) `beetle_psx_hw_internal_resolution`, SwanStation (`swanstation` `c79458aa0b`)
//! `swanstation_GPU_ResolutionScale`, Flycast (`flycast` `ec8e714899`)
//! `reicast_internal_resolution`, Mupen64Plus-Next (`mupen64plus-libretro-nx` `8623e490a8`)
//! `mupen64plus-43screensize`, `mupen64plus-169screensize` and
//! `mupen64plus-parallel-rdp-upscaling`, melonDS (`melonDS` `4081e8358e`) and melonDS DS
//! (`melonds-ds` `f394adbacb`) `melonds_opengl_resolution`. SwanStation renamed its option from
//! `duckstation_GPU.ResolutionScale` in commit `bc5f6c8d` (2023-02-24); a `SwanStation.opt` that
//! still holds the old key is ignored by the core.

use crate::intent::{NativeKey, SemanticEntry};

use super::names::CONFIG;

/// Each core with a resolution option, as its options file is named, and the options.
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

/// The native keys `entry` writes: a display profile's aspect and resolution. A layout writes
/// none here.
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
