//! The port through which the loader learns what the adapters know.

use super::model::{DisplayProfile, Layout, NativeKey, TargetKind};

/// A semantic entry, as handed to the catalog to learn which native keys it writes.
#[derive(Debug, Clone, Copy)]
pub enum SemanticEntry<'a> {
    Profile(&'a DisplayProfile),
    Layout(&'a Layout),
}

/// What the adapters know about targets, asked by the loader.
pub trait TargetCatalog {
    /// Whether an adapter exists by this name, and for an emulator or a frontend.
    /// Never [`TargetKind::Generic`]: a generic target is one no adapter knows.
    fn kind(&self, target: &str) -> Option<TargetKind>;

    /// The native keys `entry` writes in `target`'s configs.
    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey>;
}
