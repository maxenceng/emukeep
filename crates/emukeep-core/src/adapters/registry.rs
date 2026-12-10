//! The adapter registry: which targets have a named adapter, and the adapter of each target.

use std::path::Path;

use super::adapter::Adapter;
use super::dolphin::{self, DolphinAdapter};
use super::generic::GenericFileAdapter;
use super::host::Host;
use crate::intent::{AdapterKind, NativeKey, SemanticEntry, Target, TargetCatalog, TargetKind};

/// Every adapter there is: the named ones, and the generic file adapter for any other target.
#[derive(Debug, Clone)]
pub struct AdapterRegistry {
    host: Host,
}

impl AdapterRegistry {
    /// A registry for the user whose home dir is `home`: where `~` points in a generic target's
    /// paths.
    pub fn new(home: &Path) -> Self {
        Self::on(Host::at(home))
    }

    /// A registry for `host`: its home, variables and installs.
    pub fn on(host: Host) -> Self {
        Self { host }
    }

    /// The adapter of `target`, called `name` in the intent.
    pub fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        if let (TargetKind::Emulator, Some(Named::Dolphin)) = (target.kind, named(name)) {
            return Some(Box::new(DolphinAdapter::new(name, self.host.clone())));
        }
        match target.kind {
            TargetKind::Generic => Some(Box::new(GenericFileAdapter::new(
                name,
                target,
                &self.host.home,
            ))),
            TargetKind::Emulator | TargetKind::Frontend => None,
        }
    }
}

impl TargetCatalog for AdapterRegistry {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        named(target).map(|_| AdapterKind::Emulator)
    }

    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey> {
        match named(target) {
            Some(Named::Dolphin) => dolphin::owned_keys(entry),
            None => Vec::new(),
        }
    }

    fn game_id_problem(&self, target: &str, id: &str) -> Option<String> {
        match named(target)? {
            Named::Dolphin => dolphin::check_game_id(id).err(),
        }
    }
}

/// The targets that have a named adapter, by the name the intent gives them.
enum Named {
    Dolphin,
}

fn named(target: &str) -> Option<Named> {
    match target {
        "dolphin" => Some(Named::Dolphin),
        _ => None,
    }
}
