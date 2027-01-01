use crate::intent::{NativeKey, SemanticEntry};

pub(super) const GAME_FILE: &str = "GameSettings.ini";

const DISPLAY: [(&str, &str); 2] = [("GFX.ini", "Settings"), (GAME_FILE, "Video_Settings")];

const GAMECUBE: &[&str] = &[
    "Device",
    "Buttons/A",
    "Buttons/B",
    "Buttons/X",
    "Buttons/Y",
    "Buttons/Z",
    "Buttons/Start",
    "Main Stick/Up",
    "Main Stick/Down",
    "Main Stick/Left",
    "Main Stick/Right",
    "Main Stick/Modifier",
    "C-Stick/Up",
    "C-Stick/Down",
    "C-Stick/Left",
    "C-Stick/Right",
    "Triggers/L",
    "Triggers/R",
    "Triggers/L-Analog",
    "Triggers/R-Analog",
    "D-Pad/Up",
    "D-Pad/Down",
    "D-Pad/Left",
    "D-Pad/Right",
];

const WII: &[&str] = &[
    "Device",
    "Buttons/A",
    "Buttons/B",
    "Buttons/1",
    "Buttons/2",
    "Buttons/-",
    "Buttons/+",
    "Buttons/Home",
    "D-Pad/Up",
    "D-Pad/Down",
    "D-Pad/Left",
    "D-Pad/Right",
    "IR/Up",
    "IR/Down",
    "IR/Left",
    "IR/Right",
    "IR/Recenter",
    "IR/Relative Input",
    "Shake/X",
    "Shake/Y",
    "Shake/Z",
    "Nunchuk/Buttons/C",
    "Nunchuk/Buttons/Z",
    "Nunchuk/Stick/Up",
    "Nunchuk/Stick/Down",
    "Nunchuk/Stick/Left",
    "Nunchuk/Stick/Right",
    "Nunchuk/Shake/X",
    "Nunchuk/Shake/Y",
    "Nunchuk/Shake/Z",
    "Classic/Buttons/A",
    "Classic/Buttons/B",
    "Classic/Buttons/X",
    "Classic/Buttons/Y",
    "Classic/Buttons/ZL",
    "Classic/Buttons/ZR",
    "Classic/Buttons/-",
    "Classic/Buttons/+",
    "Classic/Buttons/Home",
    "Classic/Triggers/L",
    "Classic/Triggers/R",
    "Classic/Triggers/L-Analog",
    "Classic/Triggers/R-Analog",
    "Classic/Left Stick/Up",
    "Classic/Left Stick/Down",
    "Classic/Left Stick/Left",
    "Classic/Left Stick/Right",
    "Classic/Right Stick/Up",
    "Classic/Right Stick/Down",
    "Classic/Right Stick/Left",
    "Classic/Right Stick/Right",
    "Classic/D-Pad/Up",
    "Classic/D-Pad/Down",
    "Classic/D-Pad/Left",
    "Classic/D-Pad/Right",
    "Rumble/Motor",
];

const PADS: [u8; 4] = [1, 2, 3, 4];

pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => std::iter::once("Device")
            .chain(super::layout::HOTKEYS.iter().map(|(_, key)| *key))
            .map(|key| NativeKey::new("Hotkeys.ini", Some("Hotkeys"), key))
            .collect(),
        SemanticEntry::Profile(profile) => {
            let wanted = [
                (profile.target.is_some(), "InternalResolution"),
                (profile.aspect.is_some(), "AspectRatio"),
            ];
            DISPLAY
                .iter()
                .flat_map(|(file, section)| {
                    wanted
                        .iter()
                        .filter(|(set, _)| *set)
                        .map(move |(_, key)| NativeKey::new(file, Some(section), key))
                })
                .collect()
        }
        SemanticEntry::Layout(layout) => match layout.system.as_str() {
            "gamecube" => bindings("GCPadNew.ini", "GCPad", GAMECUBE, "PadProfile"),
            "wii" => {
                let motion = layout.names_motion().then_some(&super::layout::MOTION[..]);
                let keys: Vec<&str> = WII
                    .iter()
                    .copied()
                    .chain(motion.into_iter().flatten().map(|(key, _)| *key))
                    .collect();
                bindings("WiimoteNew.ini", "Wiimote", &keys, "WiimoteProfile")
            }
            _ => Vec::new(),
        },
    }
}

fn bindings(file: &str, section: &str, keys: &[&str], selector: &str) -> Vec<NativeKey> {
    let configs = PADS.iter().flat_map(|n| {
        keys.iter()
            .map(move |key| NativeKey::new(file, Some(&format!("{section}{n}")), key))
    });
    let selectors = PADS
        .iter()
        .map(|n| NativeKey::new(GAME_FILE, Some("Controls"), &format!("{selector}{n}")));
    configs.chain(selectors).collect()
}
