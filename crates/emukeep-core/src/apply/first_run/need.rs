//! Which installs of a target must be started once before the intent can be written.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::adapters::{Adapter, AdapterError, Install};
use crate::display::Matched;
use crate::intent::{Content, Intent, NativeEntry, Scope};

/// One first run to make.
#[derive(Debug, Clone)]
pub struct Pending {
    pub install: Install,
    /// The config files the run is done once it has written, by logical name.
    pub written: Vec<(String, PathBuf)>,
}

impl Pending {
    pub fn paths(&self) -> Vec<PathBuf> {
        self.written.iter().map(|(_, path)| path.clone()).collect()
    }
}

/// The first runs `name` needs: each install whose main config is missing while the intent has
/// something to write that needs a file that is not there. A target with no main config of its own
/// needs one while a file the intent writes is missing. Installs that share a config get one.
///
/// `layouts` says whether the layouts and hotkeys write anything in an install; it is asked only
/// of an install whose config is missing, as answering it may list the pads.
pub fn needed(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    installs: &[Install],
    display: Option<&Matched>,
    layouts: &dyn Fn(&Install) -> bool,
) -> Vec<Pending> {
    let mut pending: Vec<Pending> = Vec::new();
    for install in installs {
        let entries = global_entries(intent, name, display);
        let written = match adapter.main_config() {
            Some(main) => {
                let Some(path) = lacking(adapter, install, main) else {
                    continue;
                };
                if !writes(adapter, intent, name, install, display, &entries) && !layouts(install) {
                    continue;
                }
                vec![(main.to_owned(), path)]
            }
            None => {
                let mut files: Vec<(String, PathBuf)> = Vec::new();
                for entry in &entries {
                    let file = &entry.key.file;
                    if let Some(path) = lacking(adapter, install, file)
                        && !files.iter().any(|(_, held)| *held == path)
                    {
                        files.push((file.clone(), path));
                    }
                }
                if files.is_empty() {
                    continue;
                }
                files
            }
        };
        let new = Pending {
            install: install.clone(),
            written,
        };
        match pending.iter_mut().find(|held| held.paths() == new.paths()) {
            // The one of them that can be started is the one that is.
            Some(held) if adapter.first_run_command(&held.install).is_none() => *held = new,
            Some(_) => {}
            None => pending.push(new),
        }
    }
    pending
}

/// The path of `file` when it is not there and the target does not make it itself. A link that
/// leads nowhere is there: it is the user's, such as a config on a card that is not in.
pub(super) fn lacking(adapter: &dyn Adapter, install: &Install, file: &str) -> Option<PathBuf> {
    match adapter.open(install, file) {
        Err(AdapterError::NotFound { path, .. }) if path.is_absolute() && !there(&path) => {
            Some(path)
        }
        _ => None,
    }
}

/// Whether anything is at `path`, a link that leads nowhere included.
pub(super) fn there(path: &Path) -> bool {
    !matches!(fs::symlink_metadata(path), Err(err) if err.kind() == io::ErrorKind::NotFound)
}

/// The native entries written whatever the game: the global ones and the matched profile's.
pub fn global_entries<'a>(
    intent: &'a Intent,
    name: &str,
    display: Option<&Matched>,
) -> Vec<&'a NativeEntry> {
    intent
        .entries()
        .iter()
        .filter(|entry| {
            entry.target == name
                && match &entry.scope {
                    Scope::Global => true,
                    Scope::Profile(profile) => {
                        display.is_some_and(|matched| matched.profile == *profile)
                    }
                    Scope::Game { .. } => false,
                }
        })
        .collect()
}

/// Whether the intent writes something of `name`, layouts aside, that needs a file that is not
/// there.
fn writes(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    install: &Install,
    display: Option<&Matched>,
    entries: &[&NativeEntry],
) -> bool {
    let missing = |file: &str| lacking(adapter, install, file).is_some();
    let profile = display.is_some_and(|matched| {
        adapter
            .display_entries(install, matched)
            // What could not be worked out is something to write; staging says why.
            .map_or(true, |out| out.entries.iter().any(|e| missing(&e.key.file)))
    });
    // A game's file that starts as a copy of the main one cannot be opened without it.
    let games = intent.entries().iter().any(|entry| {
        entry.target == name
            && matches!(&entry.scope, Scope::Game { id, .. } if matches!(
                adapter.open_game(install, id, &entry.key.file),
                Err(AdapterError::NotFound { .. })
            ))
    });
    let content = intent.content().iter().any(|item| {
        item.target == name
            && item.scope == Scope::Global
            && match &item.content {
                Content::Enable(_) => true,
                Content::Place(relative) => adapter.stages_placed_file(relative),
            }
    });
    entries.iter().any(|entry| missing(&entry.key.file)) || profile || games || content
}
