//! The native keys DuckStation's semantic entries own: what display profiles write, and what
//! controller layouts write. A global or profile-scoped native entry on one of them next to a
//! semantic entry is refused at load. A per-game entry is not: it overrides semantic entries as
//! it overrides global ones, so the game-file keys listed here say what a semantic entry writes
//! for a game, not what is refused. Turning a profile or a layout into values for these keys is
//! not done here.

use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, GAME_FILE};

/// The binding keys of a pad section `[PadN]` for the digital and the analog controller
/// (`digital_controller.cpp` and `analog_controller.cpp`, `s_binding_info`): the buttons, the
/// sticks and the two motors. The analog LED is a light, not a binding to a pad.
pub(super) const BINDINGS: &[&str] = &[
    "Up",
    "Right",
    "Down",
    "Left",
    "Triangle",
    "Circle",
    "Cross",
    "Square",
    "Select",
    "Start",
    "Analog",
    "L1",
    "R1",
    "L2",
    "R2",
    "L3",
    "R3",
    "LLeft",
    "LRight",
    "LDown",
    "LUp",
    "RLeft",
    "RRight",
    "RDown",
    "RUp",
    "LargeMotor",
    "SmallMotor",
];

/// The `[Hotkeys]` keys the hotkey set writes.
const HOTKEYS: &[&str] = &[
    "PowerOff",
    "OpenPauseMenu",
    "SaveSelectedSaveState",
    "LoadSelectedSaveState",
    "SelectNextSaveStateSlot",
    "SelectPreviousSaveStateSlot",
    "ToggleFastForward",
];

/// The pad sections DuckStation has: two ports, each with a multitap of four
/// (`NUM_CONTROLLER_AND_CARD_PORTS`).
const PADS: std::ops::RangeInclusive<u8> = 1..=8;

/// The native keys `entry` writes. A profile owns the upscale multiplier it has a target for and
/// the aspect it sets, in `settings.ini` and in a game's file; a layout owns every binding of the
/// pads of `psx`, and the per-game keys that make a game use its own bindings or an input
/// profile. A system DuckStation does not emulate owns none.
pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => HOTKEYS
            .iter()
            .map(|key| NativeKey::new(CONFIG, Some("Hotkeys"), key))
            .collect(),
        SemanticEntry::Profile(profile) => {
            let wanted = [
                (profile.target.is_some(), "GPU", "ResolutionScale"),
                (profile.aspect.is_some(), "Display", "AspectRatio"),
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
        SemanticEntry::Layout(layout) if layout.system == "ps1" => {
            let bindings = PADS.flat_map(|n| {
                BINDINGS
                    .iter()
                    .chain(&["Type"])
                    .map(move |key| NativeKey::new(CONFIG, Some(&format!("Pad{n}")), key))
            });
            let sources = ["SDL", "SDLControllerEnhancedMode"]
                .map(|key| NativeKey::new(CONFIG, Some("InputSources"), key));
            bindings
                .chain(sources)
                .chain(
                    ["UseGameSettingsForController", "InputProfileName"]
                        .map(|key| NativeKey::new(GAME_FILE, Some("ControllerPorts"), key)),
                )
                .collect()
        }
        SemanticEntry::Layout(_) => Vec::new(),
    }
}
