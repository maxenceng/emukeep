//! The native keys PCSX2's semantic entries own: what display profiles write, and what controller
//! layouts write. A global or profile-scoped native entry on one of them next to a semantic entry
//! is refused at load. A per-game entry is not: it overrides semantic entries as it overrides
//! global ones, so the game-file keys listed here say what a semantic entry writes for a game, not
//! what is refused. Turning a profile or a layout into values for these keys is not done here.

use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, GAME_FILE};

/// The binding keys of a pad section `[PadN]`, as `PCSX2.ini` holds them for a DualShock 2
/// (`PadDualshock2.cpp`, `s_bindings`): the buttons, the sticks and the two motors.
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
    "L1",
    "L2",
    "R1",
    "R2",
    "L3",
    "R3",
    "Analog",
    "Pressure",
    "LUp",
    "LRight",
    "LDown",
    "LLeft",
    "RUp",
    "RRight",
    "RDown",
    "RLeft",
    "LargeMotor",
    "SmallMotor",
];

/// The `[Hotkeys]` keys the hotkey set writes: shut down, the pause menu, the two save state
/// actions, the two slot ones and turbo.
const HOTKEYS: &[&str] = &[
    "ShutdownVM",
    "OpenPauseMenu",
    "SaveStateToSlot",
    "LoadStateFromSlot",
    "NextSaveStateSlot",
    "PreviousSaveStateSlot",
    "ToggleTurbo",
];

/// The pad sections PCSX2 has: two ports, each with a multitap of four.
const PADS: std::ops::RangeInclusive<u8> = 1..=8;

/// The native keys `entry` writes. A profile owns the upscale multiplier it has a target for and
/// the aspect it sets, in `PCSX2.ini` and in a game's file; a layout owns every binding of the
/// pads of `ps2` and the per-game profile name that selects them. A system PCSX2 does not emulate
/// owns none.
pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => HOTKEYS
            .iter()
            .map(|key| NativeKey::new(CONFIG, Some("Hotkeys"), key))
            .collect(),
        SemanticEntry::Profile(profile) => {
            let wanted = [
                (profile.target.is_some(), "upscale_multiplier"),
                (profile.aspect.is_some(), "AspectRatio"),
            ];
            [CONFIG, GAME_FILE]
                .iter()
                .flat_map(|file| {
                    wanted
                        .iter()
                        .filter(|(set, _)| *set)
                        .map(move |(_, key)| NativeKey::new(file, Some("EmuCore/GS"), key))
                })
                .collect()
        }
        SemanticEntry::Layout(layout) if layout.system == "ps2" => {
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
                .chain([NativeKey::new(
                    GAME_FILE,
                    Some("EmuCore"),
                    "InputProfileName",
                )])
                .collect()
        }
        SemanticEntry::Layout(_) => Vec::new(),
    }
}
