//! The native keys Cemu's semantic entries own: what controller layouts write. A global or
//! profile-scoped native entry on one of them next to a layout is refused at load. A per-game
//! entry is not: it overrides a layout as it overrides a global entry, so the game-file keys
//! listed here say what a layout writes for a game, not what is refused. Turning a layout into
//! values for these keys is not done here.
//!
//! A display profile owns no key: Cemu has no resolution or aspect setting, only the presets of
//! graphic packs. It owns the `Resolution` presets of the packs the intent enables when it has a
//! render target, and their `Aspect Ratio` presets when it has an aspect ([`owned_presets`]): an
//! `enable` that names one of those categories is refused at load.

use crate::intent::{NativeKey, SemanticEntry};

use super::GAME_FILE;

/// The players Cemu has (`InputManager::kMaxController`), whose bindings are
/// `controllerProfiles/controller<N>.xml`, counted from 0.
const PLAYERS: std::ops::Range<u8> = 0..8;

/// The most bindings a profile holds: one `<entry>` for each of the GamePad's buttons
/// (`VPADController::kButtonId_Max`, which counts the first, 1, as the first button), in a
/// controller's `<mappings>`.
const MAPPINGS: std::ops::Range<u8> = 0..27;

/// The native keys `entry` writes. A layout owns every binding and setting of the controller
/// files of `wiiu`, which it writes whole, and the per-game profile name of each player that makes a game use a controller
/// profile (`[Controller] controller1` to `controller8` of `GameProfile::Load`, which count from
/// 1). A system Cemu does not emulate owns none.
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
            // The layout writes each player's whole profile file, so the settings around the
            // bindings are its own too: a native entry on them would be replaced unseen.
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

/// The preset categories of the graphic packs `entry` chooses: a profile with a render target
/// chooses each pack's `Resolution`, and one with an aspect its `Aspect Ratio`.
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
