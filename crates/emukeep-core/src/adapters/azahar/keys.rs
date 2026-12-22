//! The native keys Azahar's semantic entries own: what display profiles write, and what controller
//! layouts write. A global or profile-scoped native entry on one of them next to a semantic entry
//! is refused at load. A per-game entry is not: it overrides semantic entries as it overrides
//! global ones, so the game-file keys listed here say what a semantic entry writes for a game, not
//! what is refused. Turning a profile or a layout into values for these keys is not done here.
//!
//! A display profile owns the resolution only: `aspect_ratio` is read by the Android app alone,
//! and desktop Azahar has no docked mode.

use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, GAME_FILE};

/// The binding keys of an input profile (`Settings::NativeButton::mapping` and
/// `NativeAnalog::mapping` in `settings.h`), saved as `profiles\N\<name>` in `[Controls]`.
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

/// The input profiles whose bindings a layout owns, counted from 1 as Qt numbers an array. Azahar
/// keeps as many as the user makes (`[Controls] profiles\size`), so a native entry on a ninth one
/// is not refused next to a layout.
const PROFILES: std::ops::RangeInclusive<u8> = 1..=8;

/// The native keys `entry` writes. A profile owns the resolution it has a target for, in
/// `qt-config.ini` and in a game's file; a layout owns every binding of the input profiles when
/// it is for `3ds`. A system Azahar does not emulate owns none.
pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => Vec::new(),
        SemanticEntry::Profile(profile) if profile.target.is_some() => [CONFIG, GAME_FILE]
            .iter()
            .map(|file| NativeKey::new(file, Some("Renderer"), "resolution_factor"))
            .collect(),
        SemanticEntry::Layout(layout) if layout.system == "3ds" => {
            // The motion device is the layout's only when it names a motion source: the 3DS has
            // none by default, and Azahar's own is kept.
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
