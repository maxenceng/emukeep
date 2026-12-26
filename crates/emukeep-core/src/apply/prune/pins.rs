//! The keys the intent pins: every key it sets, which prune never removes, including the keys a
//! layout writes into a game's file.

use crate::adapters::{GameFile, Reach};
use crate::intent::{Intent, NativeEntry, NativeKey, Scope, SemanticEntry, TargetCatalog};

/// What the intent sets for one target.
pub(super) struct Pins<'a> {
    entries: Vec<&'a NativeEntry>,
    /// The keys of each semantic entry, with the games of a layout it is for: `None` for an entry
    /// that is not a layout, which is for every game.
    semantic: Vec<(Vec<NativeKey>, Option<Vec<String>>)>,
}

impl<'a> Pins<'a> {
    pub fn of(intent: &'a Intent, catalog: &dyn TargetCatalog, target: &str) -> Self {
        let mut semantic = Vec::new();
        for profile in intent.profiles() {
            semantic.push((
                catalog.semantic_keys(target, SemanticEntry::Profile(profile)),
                None,
            ));
        }
        for layout in intent.layouts() {
            semantic.push((
                catalog.semantic_keys(target, SemanticEntry::Layout(layout)),
                Some(layout.games.keys().cloned().collect()),
            ));
        }
        if let Some(hotkeys) = intent.hotkeys() {
            semantic.push((
                catalog.semantic_keys(target, SemanticEntry::Hotkeys(hotkeys)),
                None,
            ));
        }
        Self {
            entries: intent
                .entries()
                .iter()
                .filter(|entry| entry.target == target)
                .collect(),
            semantic,
        }
    }

    /// Whether the intent sets `key` of `file`.
    pub fn pinned(&self, file: &GameFile, key: &NativeKey) -> bool {
        let same_key = |other: &NativeKey| {
            names(&other.section, &key.section) && other.key.eq_ignore_ascii_case(&key.key)
        };
        let entries = self.entries.iter().any(|entry| {
            same_key(&entry.key) && reaches(&file.reach, &entry.key.file, &entry.scope)
        });
        entries
            || self.semantic.iter().any(|(keys, games)| {
                keys.iter()
                    .any(|other| same_key(other) && semantic_in(file, other, games.as_deref()))
            })
    }

    /// Whether the intent sets anything of `file`.
    pub fn reaches(&self, file: &GameFile) -> bool {
        self.entries
            .iter()
            .any(|entry| reaches(&file.reach, &entry.key.file, &entry.scope))
            || self.semantic.iter().any(|(keys, games)| {
                keys.iter()
                    .any(|other| semantic_in(file, other, games.as_deref()))
            })
    }
}

/// Whether a semantic entry's key `other` lands in `file`. A layout written for a game puts its
/// keys in that game's file, whichever logical file the adapter names them in for the global
/// layout (RetroArch writes `retroarch.cfg`'s keys into a game's override), so any file of the
/// game holds them. An entry for every game lands only in the logical file it names.
fn semantic_in(file: &GameFile, other: &NativeKey, games: Option<&[String]>) -> bool {
    match games {
        Some(games) => file
            .reach
            .iter()
            .filter_map(|reach| reach.game.as_ref())
            .any(|game| games.contains(game)),
        None => file.reach.iter().any(|reach| reach.file == other.file),
    }
}

fn names(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    }
}

/// Whether an entry for logical file `file` in `scope` reaches a file named by `reach`.
fn reaches(reach: &[Reach], file: &str, scope: &Scope) -> bool {
    reach.iter().any(|reach| {
        reach.file == file
            && match (&reach.game, scope) {
                (Some(id), Scope::Game { id: game, .. }) => id == game,
                (Some(_), _) => false,
                (None, Scope::Game { .. }) => false,
                (None, _) => true,
            }
    })
}
