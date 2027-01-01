use super::model::{DisplayProfile, HotkeyEntry, Layout, NativeKey, TargetKind};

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

#[derive(Debug, Clone, Copy)]
pub enum SemanticEntry<'a> {
    Profile(&'a DisplayProfile),
    Layout(&'a Layout),
    Hotkeys(&'a HotkeyEntry),
}

pub trait TargetCatalog {
    fn kind(&self, target: &str) -> Option<AdapterKind>;

    fn takes_native_entries(&self, _target: &str) -> bool {
        true
    }

    fn probes(&self, _target: &str) -> bool {
        true
    }

    fn declares_paths(&self, _target: &str) -> bool {
        false
    }

    fn twin(&self, _target: &str, _key: &NativeKey) -> Result<Option<NativeKey>, String> {
        Ok(None)
    }

    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey>;

    fn semantic_presets(&self, _target: &str, _entry: SemanticEntry<'_>) -> Vec<String> {
        Vec::new()
    }

    fn game_id_problem(&self, _target: &str, _id: &str) -> Option<String> {
        None
    }

    fn layout_renderers(&self, _system: &str) -> Option<Vec<String>> {
        None
    }

    fn layout_game_id_problem(&self, _system: &str, _id: &str) -> Option<String> {
        None
    }

    fn layout_motion_problem(
        &self,
        _system: &str,
        _motion: crate::layout::Motion,
    ) -> Option<String> {
        None
    }

    fn game_key_problem(&self, _target: &str, _key: &NativeKey) -> Option<String> {
        None
    }

    fn enabling_owns(&self, _target: &str, _key: &NativeKey) -> bool {
        false
    }

    fn takes_presets(&self, _target: &str) -> bool {
        false
    }

    fn game_content_problem(&self, _target: &str, _id: &str) -> Option<String> {
        None
    }
}
