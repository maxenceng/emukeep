//! The native keys Cemu's semantic entries own: what controller layouts write. A global or
//! profile-scoped native entry on one of them next to a layout is refused at load. A per-game
//! entry is not: it overrides a layout as it overrides a global entry, so the game-file keys
//! listed here say what a layout writes for a game, not what is refused. Turning a layout into
//! values for these keys is not done here.
//!
//! A display profile owns no key: Cemu has no resolution or aspect setting, only the presets of
//! graphic packs, which are chosen at launch and are the user's own choice when `enable` names
//! them, so a preset named there wins over the one a profile would pick.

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
