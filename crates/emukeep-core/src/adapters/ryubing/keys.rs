//! The native keys Ryubing's semantic entries own. A display profile owns the resolution it has a
//! target for (`res_scale`, with `res_scale_custom` for a fraction), the aspect it sets and the
//! docked flag it sets; a `switch` layout owns the pad lists (`input_config`,
//! `player_input_assignments`) and a game's `use_input_global_config`, which says whether the
//! game's file takes the pads of the global one (`AppHost`). A global or profile-scoped native
//! entry on one of them next to a semantic entry is refused at load; a per-game entry is not, it
//! wins. Turning a profile or a layout into values is not done here.

use crate::intent::{NativeKey, SemanticEntry};

use super::CONFIG;

pub(super) fn owned(entry: SemanticEntry<'_>) -> Vec<NativeKey> {
    let key = |name: &str| NativeKey::new(CONFIG, None, name);
    match entry {
        SemanticEntry::Profile(profile) => {
            let mut keys = Vec::new();
            if profile.target.is_some() {
                keys.extend([key("res_scale"), key("res_scale_custom")]);
            }
            if profile.aspect.is_some() {
                keys.push(key("aspect_ratio"));
            }
            if profile.docked.is_some() {
                keys.push(key("docked_mode"));
            }
            keys
        }
        SemanticEntry::Layout(layout) if layout.system == "switch" => vec![
            key("input_config"),
            key("player_input_assignments"),
            key("use_input_global_config"),
        ],
        SemanticEntry::Layout(_) => Vec::new(),
    }
}
