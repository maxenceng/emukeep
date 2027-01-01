use crate::intent::{NativeKey, SemanticEntry};

use super::{CONFIG, GAME_FILE};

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

const HOTKEYS: &[&str] = &[
    "ShutdownVM",
    "OpenPauseMenu",
    "SaveStateToSlot",
    "LoadStateFromSlot",
    "NextSaveStateSlot",
    "PreviousSaveStateSlot",
    "ToggleTurbo",
];

const PADS: std::ops::RangeInclusive<u8> = 1..=8;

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
