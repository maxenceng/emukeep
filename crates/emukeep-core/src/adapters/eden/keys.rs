//! The native keys Eden's semantic entries own: what display profiles write, and what controller
//! layouts write. A global or profile-scoped native entry on one of them next to a semantic entry
//! is refused at load. A per-game entry is not: it overrides semantic entries as it overrides
//! global ones, so the game-file keys listed here say what a semantic entry writes for a game, not
//! what is refused. Turning a profile or a layout into values for these keys is not done here.

use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, GAME_FILE};

/// The binding keys of a player (`Settings::NativeButton`, `NativeAnalog`, `NativeMotion` and
/// `NativeVibration` in `settings_input.cpp`), saved as `player_N_<name>` in `[Controls]`.
const BINDINGS: &[&str] = &[
    "button_a",
    "button_b",
    "button_x",
    "button_y",
    "button_lstick",
    "button_rstick",
    "button_l",
    "button_r",
    "button_zl",
    "button_zr",
    "button_plus",
    "button_minus",
    "button_dleft",
    "button_dup",
    "button_dright",
    "button_ddown",
    "button_slleft",
    "button_srleft",
    "button_home",
    "button_screenshot",
    "button_slright",
    "button_srright",
    "lstick",
    "rstick",
    "motionleft",
    "motionright",
    "left_vibration_device",
    "right_vibration_device",
    "vibration_enabled",
    "connected",
    "type",
];

/// The players Eden has (`Settings::NativeButton` is per `players[8]`), counted from 0.
const PLAYERS: std::ops::RangeInclusive<u8> = 0..=7;

/// The native keys `entry` writes. A profile owns the resolution it has a target for, the aspect
/// it sets and the docked flag whether it sets it or not (unset, it follows the device, and the
/// Switch layouts follow it too), in `qt-config.ini` and in a game's file; a layout owns
/// every binding of the players of `switch`, and the per-game profile name of each player that
/// makes a game use an input profile. A system Eden does not emulate owns none.
pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => vec![NativeKey::new(CONFIG, Some("UI"), super::layout::EXIT)],
        SemanticEntry::Profile(profile) => {
            let wanted = [
                (profile.target.is_some(), "Renderer", "resolution_setup"),
                (profile.aspect.is_some(), "Renderer", "aspect_ratio"),
                (true, "System", "use_docked_mode"),
            ];
            [CONFIG, GAME_FILE]
                .iter()
                .flat_map(|file| {
                    wanted
                        .iter()
                        .filter(|(set, _, _)| *set)
                        .map(move |(_, section, key)| NativeKey::new(file, Some(section), key))
                })
                .collect()
        }
        SemanticEntry::Layout(layout) if layout.system == "switch" => {
            let bindings = PLAYERS.flat_map(|n| {
                BINDINGS.iter().map(move |key| {
                    NativeKey::new(CONFIG, Some("Controls"), &format!("player_{n}_{key}"))
                })
            });
            let profiles = PLAYERS.map(|n| {
                NativeKey::new(
                    GAME_FILE,
                    Some("Controls"),
                    &format!("player_{n}_profile_name"),
                )
            });
            let mouse = NativeKey::new(CONFIG, Some("Controls"), "mouse_panning");
            bindings.chain(profiles).chain([mouse]).collect()
        }
        SemanticEntry::Layout(_) => Vec::new(),
    }
}
