//! Staging the intent in a target's files, in memory: nothing is written here.

use std::path::PathBuf;

use super::placements::{self, Placement};
use super::{Change, games, translate};
use crate::adapters::{Adapter, AdapterError, GameFiles, Install, OpenFile, stage_entries};
use crate::intent::{Intent, NativeEntry, NativeKey, Scope};

/// What a target's files hold once the intent is in them, in memory, for each install.
pub(super) struct Staged {
    pub installs: Vec<StagedInstall>,
    /// Global content to place once the files are saved.
    pub placements: Vec<Placement>,
}

pub(super) struct StagedInstall {
    pub install: Install,
    /// The target's own files whose bytes change.
    pub own: Vec<OpenFile>,
    /// Each game with something to write, by native id.
    pub games: Vec<(String, GameFiles)>,
    /// The keys each staged settings file was staged with, to read back once it is saved.
    pub expected: Vec<Expected>,
    /// The content placed or enabled for games, which the settings keys do not say.
    pub content: Vec<Change>,
}

/// How to reopen a settings file of an install after it is saved.
pub(super) enum Reopen {
    Own { file: String },
    Game { id: String, file: String },
}

/// The keys of one settings file, which must read back as staged.
pub(super) struct Expected {
    pub reopen: Reopen,
    pub path: PathBuf,
    pub keys: Vec<NativeKey>,
}

impl StagedInstall {
    /// The files of the install that are saved, in the order they are: the target's own, then
    /// each game's.
    pub fn changed(&self) -> impl Iterator<Item = &OpenFile> {
        self.own
            .iter()
            .chain(self.games.iter().flat_map(|(_, files)| files.changed()))
    }

    /// The file `expected` is about, as it is staged, when it is one that is saved.
    pub fn staged_file(&self, expected: &Expected) -> Option<&OpenFile> {
        self.changed().find(|file| file.path == expected.path)
    }

    /// `expected`'s file opened again from disk.
    pub fn reopen(&self, adapter: &dyn Adapter, expected: &Expected) -> Result<OpenFile, String> {
        let reopened = match &expected.reopen {
            Reopen::Own { file } => adapter.open(&self.install, file),
            Reopen::Game { id, file } => adapter.open_game(&self.install, id, file),
        };
        reopened.map_err(|err| format!("{} could not be reopened: {err}", expected.path.display()))
    }
}

impl Staged {
    /// Whether the intent changes nothing.
    pub fn is_empty(&self) -> bool {
        self.placements.is_empty()
            && self
                .installs
                .iter()
                .all(|staged| staged.changed().next().is_none())
    }
}

/// Stages the intent's entries for `name` in every install. The reason, when the adapter or a
/// codec refuses; nothing is staged in part.
pub(super) fn stage(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    installs: Vec<Install>,
) -> Result<Staged, String> {
    let global: Vec<&NativeEntry> = intent
        .entries()
        .iter()
        .filter(|e| e.target == name && e.scope == Scope::Global)
        .collect();
    let mut staged = Vec::new();
    for install in installs {
        let entries = translate::entries(adapter, &install, &global)?;
        let own = stage_entries(adapter, &install, &entries).map_err(describe)?;
        let mut expected = Vec::new();
        for file in logical_files(&entries) {
            let Some(path) = install.files.get(file) else {
                continue;
            };
            if own.iter().any(|staged| &staged.path == path) {
                expected.push(Expected {
                    reopen: Reopen::Own {
                        file: file.to_owned(),
                    },
                    path: path.clone(),
                    keys: entries
                        .iter()
                        .filter(|e| e.key.file == file)
                        .map(|e| e.key.clone())
                        .collect(),
                });
            }
        }
        let staged_games = games::stage(adapter, intent, name, &install, &own)?;
        let games = staged_games.games;
        expected.extend(staged_games.expected);
        staged.push(StagedInstall {
            install,
            own,
            games,
            expected,
            content: staged_games.content,
        });
    }
    shared_files(&staged)?;
    Ok(Staged {
        installs: staged,
        placements: placements::plan(adapter, intent, name)?,
    })
}

/// Refuses installs that save different text to one file, which they may share: the last save
/// would silently undo the first. The reason names the file.
fn shared_files(installs: &[StagedInstall]) -> Result<(), String> {
    let mut seen: Vec<(&PathBuf, &str)> = Vec::new();
    for file in installs.iter().flat_map(StagedInstall::changed) {
        let text = file.codec.render();
        match seen.iter().find(|(path, _)| **path == file.path) {
            Some((_, other)) if *other != text => {
                return Err(format!(
                    "two installs share {} and need different content in it",
                    file.path.display()
                ));
            }
            Some(_) => {}
            None => seen.push((&file.path, text)),
        }
    }
    Ok(())
}

/// The logical files `entries` write, once each, in the order they first appear.
fn logical_files(entries: &[NativeEntry]) -> Vec<&str> {
    let mut files: Vec<&str> = Vec::new();
    for entry in entries {
        if !files.contains(&entry.key.file.as_str()) {
            files.push(&entry.key.file);
        }
    }
    files
}

/// What an adapter's refusal says, with a file that is there and could not be read said so.
pub(super) fn describe(err: AdapterError) -> String {
    match err {
        AdapterError::Io { path, message } => {
            format!("{} could not be read: {message}", path.display())
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
