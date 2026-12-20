//! The native keys RetroArch's semantic entries own: what a display profile writes.
//!
//! A profile with an aspect owns `aspect_ratio_index` of `retroarch.cfg`. A profile with a
//! render target owns the resolution option of each core that has one, in the core's options
//! file. A global or profile-scoped native entry on one of them next to a profile that sets it
//! is refused at load, and a per-game one is not: it wins over the profile.
//!
//! The options are read from each core's source (`libretro_core_options.h` and where the core
//! reads it), at the commit named in `docs/research`: Beetle PSX HW `beetle_psx_hw_internal_resolution`,
//! SwanStation `swanstation_GPU_ResolutionScale`, Flycast `reicast_internal_resolution`,
//! Mupen64Plus-Next `mupen64plus-43screensize`, `mupen64plus-169screensize` and
//! `mupen64plus-parallel-rdp-upscaling`, melonDS and melonDS DS `melonds_opengl_resolution`.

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
    let SemanticEntry::Profile(profile) = entry else {
        return Vec::new();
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
