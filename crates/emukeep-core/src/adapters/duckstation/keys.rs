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

const HOTKEYS: &[&str] = &[
    "PowerOff",
    "OpenPauseMenu",
    "SaveSelectedSaveState",
    "LoadSelectedSaveState",
    "SelectNextSaveStateSlot",
    "SelectPreviousSaveStateSlot",
    "ToggleFastForward",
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
