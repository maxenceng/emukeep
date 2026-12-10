//! The adapter registry: which targets have a named adapter, and the adapter of each target.

use std::path::{Path, PathBuf};

use super::adapter::Adapter;
use super::generic::GenericFileAdapter;
use crate::intent::{AdapterKind, NativeKey, SemanticEntry, Target, TargetCatalog, TargetKind};

/// Every adapter there is. No named adapter exists yet, so every target is generic.
#[derive(Debug, Clone)]
pub struct AdapterRegistry {
    home: PathBuf,
}

impl AdapterRegistry {
    /// A registry for the user whose home dir is `home`: where `~` points in a generic target's
    /// paths.
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
        }
    }

    /// The adapter of `target`, called `name` in the intent.
    pub fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        match target.kind {
            TargetKind::Generic => {
                Some(Box::new(GenericFileAdapter::new(name, target, &self.home)))
            }
            TargetKind::Emulator | TargetKind::Frontend => None,
        }
    }
}

impl TargetCatalog for AdapterRegistry {
    fn kind(&self, _target: &str) -> Option<AdapterKind> {
        None
    }

    fn semantic_keys(&self, _target: &str, _entry: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }
}
