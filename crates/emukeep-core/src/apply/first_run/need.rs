use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::adapters::{Adapter, AdapterError, Install};
use crate::display::Matched;
use crate::intent::{Content, Intent, NativeEntry, Scope};

#[derive(Debug, Clone)]
pub struct Pending {
    pub install: Install,
    pub written: Vec<(String, PathBuf)>,
}

impl Pending {
    pub fn paths(&self) -> Vec<PathBuf> {
        self.written.iter().map(|(_, path)| path.clone()).collect()
    }
}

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
            Some(held) if adapter.first_run_command(&held.install).is_none() => *held = new,
            Some(_) => {}
            None => pending.push(new),
        }
    }
    pending
}

pub(super) fn lacking(adapter: &dyn Adapter, install: &Install, file: &str) -> Option<PathBuf> {
    match adapter.open(install, file) {
        Err(AdapterError::NotFound { path, .. }) if path.is_absolute() && !there(&path) => {
            Some(path)
        }
        _ => None,
    }
}

pub(super) fn there(path: &Path) -> bool {
    !matches!(fs::symlink_metadata(path), Err(err) if err.kind() == io::ErrorKind::NotFound)
}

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
            .map_or(true, |out| out.entries.iter().any(|e| missing(&e.key.file)))
    });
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
