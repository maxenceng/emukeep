use crate::intent::{NativeKey, SemanticEntry};

use super::GAME_FILE;

const PLAYERS: std::ops::Range<u8> = 0..8;

const MAPPINGS: std::ops::Range<u8> = 0..27;

pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    match entry {
        SemanticEntry::Hotkeys(_) => Vec::new(),
        SemanticEntry::Layout(layout) if layout.system == "wiiu" => {
            let bindings = PLAYERS.flat_map(|player| {
                MAPPINGS.flat_map(move |mapping| {
                    ["mapping", "button"].map(|key| {
                        NativeKey::new(
                            &format!("controllerProfiles/controller{player}.xml"),
                            Some(&format!(
                                "emulated_controller/controller/mappings/entry/{mapping}"
                            )),
                            key,
                        )
                    })
                })
            });
            let settings = PLAYERS.flat_map(|player| {
                let file = format!("controllerProfiles/controller{player}.xml");
                let top = ["type", "toggle_display"]
                    .map(|key| NativeKey::new(&file, Some("emulated_controller"), key));
                let device = [
                    "api",
                    "uuid",
                    "display_name",
                    "motion",
                    "rumble",
                    "ip",
                    "port",
                ]
                .map(|key| NativeKey::new(&file, Some("emulated_controller/controller"), key));
                let ranges = ["axis", "rotation", "trigger"]
                    .into_iter()
                    .flat_map(move |axis| {
                        let file = format!("controllerProfiles/controller{player}.xml");
                        ["deadzone", "range"].map(|key| {
                            NativeKey::new(
                                &file,
                                Some(&format!("emulated_controller/controller/{axis}")),
                                key,
                            )
                        })
                    });
                top.into_iter()
                    .chain(device)
                    .chain(ranges)
                    .collect::<Vec<_>>()
            });
            let profiles = PLAYERS.map(|player| {
                NativeKey::new(
                    GAME_FILE,
                    Some("Controller"),
                    &format!("controller{}", player + 1),
                )
            });
            bindings.chain(settings).chain(profiles).collect()
        }
        SemanticEntry::Layout(_) | SemanticEntry::Profile(_) => Vec::new(),
    }
}

pub(super) fn owned_presets(entry: SemanticEntry<'_>) -> Vec<String> {
    match entry {
        SemanticEntry::Profile(profile) => [
            (profile.target.is_some(), "Resolution"),
            (profile.aspect.is_some(), "Aspect Ratio"),
        ]
        .into_iter()
        .filter(|(set, _)| *set)
        .map(|(_, category)| category.to_owned())
        .collect(),
        SemanticEntry::Layout(_) | SemanticEntry::Hotkeys(_) => Vec::new(),
    }
}
