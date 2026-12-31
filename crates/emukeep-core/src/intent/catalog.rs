//! The port through which the loader learns what the adapters know.

use super::model::{DisplayProfile, HotkeyEntry, Layout, NativeKey, TargetKind};

/// What a named adapter adapts. A generic target has no named adapter, so it is not one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    Emulator,
    Frontend,
}

impl From<AdapterKind> for TargetKind {
    fn from(kind: AdapterKind) -> Self {
        match kind {
            AdapterKind::Emulator => Self::Emulator,
            AdapterKind::Frontend => Self::Frontend,
        }
    }
}

/// A semantic entry, as handed to the catalog to learn which native keys it writes.
#[derive(Debug, Clone, Copy)]
pub enum SemanticEntry<'a> {
    Profile(&'a DisplayProfile),
    Layout(&'a Layout),
    Hotkeys(&'a HotkeyEntry),
}

/// What the adapters know about targets, asked by the loader.
pub trait TargetCatalog {
    /// Whether a named adapter exists for this target, and for an emulator or a frontend.
    /// `None` for a target only the generic file adapter can handle, through `[paths]`.
    fn kind(&self, target: &str) -> Option<AdapterKind>;

    /// Whether `target` has settings of its own for a native entry to write. A frontend that
    /// takes content files only has none, and the loader refuses a native entry for it. True for
    /// a target that does not say.
    fn takes_native_entries(&self, _target: &str) -> bool {
        true
    }

    /// Whether emukeep can probe a new build of `target`, which an update channel needs. `true`
    /// for a target that does not say.
    fn probes(&self, _target: &str) -> bool {
        true
    }

    /// Whether `target`, which has a named adapter, also takes the `[paths]` a generic target
    /// declares: the files its native entries go to, with `process`, `content_dir` and `start`
    /// beside them. `false` for a target that does not say.
    fn declares_paths(&self, _target: &str) -> bool {
        false
    }

    /// The key of `target` a write to `key` is copied to, when the target keeps the setting in two
    /// files; the loader refuses an intent that sets both. `None` for a key with no twin, and for
    /// a target that does not say; the reason, when which it is cannot be told.
    fn twin(&self, _target: &str, _key: &NativeKey) -> Result<Option<NativeKey>, String> {
        Ok(None)
    }

    /// The native keys `entry` writes in `target`'s configs.
    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey>;

    /// The preset categories of the content `target` turns on that `entry` chooses (Cemu's
    /// display profile chooses the `Resolution` of a graphic pack). The loader refuses an `enable`
    /// that names one of them in an intent with such an entry: two inputs for one preset. Empty
    /// for a target that does not say.
    fn semantic_presets(&self, _target: &str, _entry: SemanticEntry<'_>) -> Vec<String> {
        Vec::new()
    }

    /// Why `id` is not a native id of `target`, when it is not; the loader refuses a game
    /// entry with it. `None` for an id the target accepts, and for a target that does not say.
    fn game_id_problem(&self, _target: &str, _id: &str) -> Option<String> {
        None
    }

    /// The targets that render a layout of `system`, by the names the intent gives them. The loader
    /// refuses a layout none of the intent's targets is one of, since nothing would write it.
    /// `None` for a catalog that does not say, and the loader then takes every layout.
    fn layout_renderers(&self, _system: &str) -> Option<Vec<String>> {
        None
    }

    /// Why `id` is not a native id of any target that renders a layout of `system`, when it is
    /// not; the loader refuses a game override of the layout with it. A system more than one
    /// target renders (Switch: Eden and Ryubing, which write ids another way) takes an id any of
    /// them takes. `None` for an id they accept, and for a catalog that does not say.
    fn layout_game_id_problem(&self, _system: &str, _id: &str) -> Option<String> {
        None
    }

    /// Why `motion` is not a source every target that renders a layout of `system` can read, when
    /// it is not; the loader refuses a layout, family or game naming it. `None` for a source they
    /// all read, and for a catalog that does not say.
    fn layout_motion_problem(
        &self,
        _system: &str,
        _motion: crate::layout::Motion,
    ) -> Option<String> {
        None
    }

    /// Why `key` cannot be set for a game of `target`, when it cannot: the target reads it only
    /// from its global file. The loader refuses the entry with it. `None` for a key a game's
    /// file can hold, and for a target that does not say.
    fn game_key_problem(&self, _target: &str, _key: &NativeKey) -> Option<String> {
        None
    }

    /// Whether enabling content in `target` rewrites `key`, as Eden's enabling rewrites its
    /// disabled add-ons. The loader refuses a native entry on such a key in an intent that also
    /// enables content for the target: two inputs for one setting. `false` for a target that
    /// does not say.
    fn enabling_owns(&self, _target: &str, _key: &NativeKey) -> bool {
        false
    }

    /// Whether `target` turns content on with presets, which `enable` then names beside the
    /// content (a Cemu graphic pack's). The loader refuses presets for a target that does not.
    /// `false` for a target that does not say.
    fn takes_presets(&self, _target: &str) -> bool {
        false
    }

    /// Why `target` takes no content for one game, when what it turns on or places is not the
    /// game's (a Cemu graphic pack is Cemu's, whichever titles its rules name). `id` is the
    /// game's native id. The loader refuses the entry with it. `None` for a target whose content
    /// belongs to games, and for a target that does not say.
    fn game_content_problem(&self, _target: &str, _id: &str) -> Option<String> {
        None
    }
}
