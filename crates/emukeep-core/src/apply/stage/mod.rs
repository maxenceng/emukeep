//! Staging the intent in a target's files, in memory: nothing is written here.

use std::path::PathBuf;

use super::layouts::{self, Layouts, Planned};
use super::placements::{self, Placement};
use super::{Change, games, global};
use crate::adapters::display::ProfileEntries;
use crate::adapters::{Adapter, GameFiles, Install, OpenFile, Pins, PlacedFolder, stage_global};
use crate::display::Matched;
use crate::intent::{Intent, NativeEntry, NativeKey, Scope};

/// What a target's files hold once the intent is in them, in memory, for each install.
pub(super) struct Staged {
    pub installs: Vec<StagedInstall>,
    /// Global content to place once the files are saved.
    pub placements: Vec<Placement>,
    /// What the adapter found to say while staging, which the run goes on despite.
    pub warnings: Vec<String>,
}

pub(super) struct StagedInstall {
    pub install: Install,
    /// The target's own files whose bytes change.
    pub own: Vec<OpenFile>,
    /// Every own file the intent's entries are in, changed or not: a file that already holds what
    /// this install needs still conflicts with another install that would change it.
    pub touched: Vec<PathBuf>,
    /// Each game with something to write, by native id.
    pub games: Vec<(String, GameFiles)>,
    /// The keys each staged settings file was staged with, to read back once it is saved.
    pub expected: Vec<Expected>,
    /// The folders staged to be placed whole that no game owns, such as a Cemu graphic pack.
    pub global_folders: Vec<PlacedFolder>,
    /// The content placed or enabled and the players unplugged, which the settings keys do not say.
    pub content: Vec<Change>,
    /// The files the layouts and hotkeys wrote, whole or in part: each is read back as the text
    /// that was saved, as a layout has no key list to read back.
    pub layout_files: Vec<PathBuf>,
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

    /// The folders staged to be placed whole: the target's own, then each game's.
    pub fn folders(&self) -> impl Iterator<Item = &PlacedFolder> {
        self.global_folders
            .iter()
            .chain(self.games.iter().flat_map(|(_, files)| &files.folders))
    }

    /// The file `expected` is about, as it is staged, when it is one that is saved: the copy
    /// saved last, when the file is staged more than once.
    pub fn staged_file(&self, expected: &Expected) -> Option<&OpenFile> {
        self.changed()
            .filter(|file| file.path == expected.path)
            .last()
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
            && self.installs.iter().all(|staged| {
                staged.changed().next().is_none() && staged.folders().next().is_none()
            })
    }
}

/// Stages the intent's entries for `name` in every install. The reason, when the adapter or a
/// codec refuses; nothing is staged in part.
pub(super) fn stage(
    adapter: &dyn Adapter,
    intent: &Intent,
    layouts: &dyn Layouts,
    display: Option<&Matched>,
    name: &str,
    installs: Vec<Install>,
) -> Result<Staged, String> {
    // The matched profile's native entries are written as global ones: one key may not be both,
    // which the loader refuses, so none of them is overridden here.
    let named: Vec<&NativeEntry> = intent
        .entries()
        .iter()
        .filter(|e| {
            e.target == name
                && match &e.scope {
                    Scope::Global => true,
                    Scope::Profile(profile) => {
                        display.is_some_and(|matched| matched.profile == *profile)
                    }
                    Scope::Game { .. } => false,
                }
        })
        .collect();
    let mut judged = intent.entries_of(name);
    judged.extend(
        named
            .iter()
            .filter(|entry| matches!(entry.scope, Scope::Profile(_))),
    );
    let mut staged = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for install in installs {
        for warning in adapter.check_entries(&install, &judged).map_err(describe)? {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        // What the profile's render target, aspect and docked flag come to in this install, but
        // for a key the intent names itself.
        let from_profile = match display {
            Some(matched) => adapter
                .display_entries(&install, matched)
                .map_err(describe)?,
            None => ProfileEntries::default(),
        };
        let own_keys: Vec<&NativeKey> = named.iter().map(|entry| &entry.key).collect();
        let profile_entries: Vec<NativeEntry> = from_profile
            .entries
            .into_iter()
            .filter(|entry| !own_keys.contains(&&entry.key))
            .collect();
        for warning in from_profile.warnings {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        let global: Vec<&NativeEntry> = named.iter().copied().chain(&profile_entries).collect();
        // The one staging `check-update` takes too; what the target keeps in two files is written
        // to both in this one run, which is saved and put back as one.
        let staged_global = stage_global(adapter, &install, &global)?;
        let entries = staged_global.entries();
        for warning in staged_global.warnings {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        let own: Vec<OpenFile> = staged_global
            .files
            .into_iter()
            .map(|(_, open)| open)
            .filter(OpenFile::changed)
            .collect();
        let global = global::stage(adapter, intent, name, &install, own, display)?;
        for warning in global.warnings {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        let (own, global_folders) = (global.own, global.folders);
        let plan = match layouts::plan(layouts, intent, name, adapter, &install)? {
            Planned::Nothing => None,
            Planned::Skipped(warning) => {
                if !warnings.contains(&warning) {
                    warnings.push(warning);
                }
                None
            }
            Planned::Plan(plan) => Some(plan),
        };
        let before_own = layouts::texts(own.iter());
        let (own, laid_out, mut unplugged) = match &plan {
            Some(plan) => {
                let found =
                    layouts::stage_global(adapter, &install, plan, own, Pins::of(&entries))?;
                let warnings = found
                    .warnings
                    .into_iter()
                    .chain(plan.warnings.clone())
                    .collect();
                (found.own, warnings, found.changes)
            }
            None => (own, Vec::new(), Vec::new()),
        };
        for warning in laid_out {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        let mut expected = Vec::new();
        let mut touched = Vec::new();
        for file in logical_files(&entries) {
            let Ok(path) = adapter.file_path(&install, file) else {
                continue;
            };
            touched.push(path.clone());
            if own.iter().any(|staged| staged.path == path) {
                expected.push(Expected {
                    reopen: Reopen::Own {
                        file: file.to_owned(),
                    },
                    path,
                    keys: entries
                        .iter()
                        .filter(|e| e.key.file == file)
                        .map(|e| e.key.clone())
                        .collect(),
                });
            }
        }
        let staged_games = games::stage(adapter, intent, name, &install, &own, &entries)?;
        for warning in staged_games.warnings {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        let mut games = staged_games.games;
        let mut layout_files = layouts::written(&before_own, own.iter());
        if let Some(plan) = &plan {
            for id in layouts::games(adapter, plan) {
                let at = match games.iter().position(|(game, _)| *game == id) {
                    Some(at) => at,
                    None => {
                        games.push((id.clone(), GameFiles::of(Vec::new())));
                        games.len() - 1
                    }
                };
                games[at].1.pins = Pins::of(&entries);
                games[at].1.own_pins = Pins::of(intent.entries().iter().filter(|entry| {
                    entry.target == name
                        && matches!(&entry.scope, Scope::Game { id: game, .. } if *game == id)
                }));
                let before = layouts::texts(games[at].1.changed());
                layouts::stage_game(adapter, &install, &id, plan, &mut games[at].1)?;
                for path in layouts::written(&before, games[at].1.changed()) {
                    if !layout_files.contains(&path) {
                        layout_files.push(path);
                    }
                }
                unplugged.extend(layouts::unplugged(
                    std::mem::take(&mut games[at].1.unplugged),
                    Some(&id),
                ));
                for warning in std::mem::take(&mut games[at].1.warnings) {
                    if !warnings.contains(&warning) {
                        warnings.push(warning);
                    }
                }
            }
        }
        expected.extend(staged_games.expected);
        let mut content = global.changes;
        content.extend(staged_games.content);
        content.extend(unplugged);
        staged.push(StagedInstall {
            install,
            own,
            touched,
            games,
            expected,
            global_folders,
            content,
            layout_files,
        });
    }
    shared_files(&staged)?;
    Ok(Staged {
        installs: staged,
        placements: placements::plan(adapter, intent, name)?,
        warnings,
    })
}

/// Refuses installs that need different text in one file, which they may share: the last save
/// would silently undo the first. An install that leaves the file as it is needs the text on disk,
/// so another that changes it conflicts too. The reason names the file.
fn shared_files(installs: &[StagedInstall]) -> Result<(), String> {
    // Per install, each file it needs and the text it needs there: `None` for what is on disk.
    let needs: Vec<Vec<(&PathBuf, Option<&str>)>> = installs.iter().map(needed).collect();
    for (index, files) in needs.iter().enumerate() {
        for (path, text) in files {
            let clash = needs[index + 1..]
                .iter()
                .flatten()
                .any(|(other, other_text)| other == path && other_text != text);
            if clash {
                return Err(format!(
                    "two installs share {} and need different content in it",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

/// The files `install` needs, with the text it saves to each or `None` where it needs the file as
/// it is.
fn needed(install: &StagedInstall) -> Vec<(&PathBuf, Option<&str>)> {
    let mut files: Vec<(&PathBuf, Option<&str>)> = install
        .changed()
        .map(|file| (&file.path, Some(file.codec.render())))
        .collect();
    let unchanged = install.touched.iter().chain(
        install
            .games
            .iter()
            .flat_map(|(_, files)| files.settings.iter().map(|file| &file.path)),
    );
    for path in unchanged {
        if !files.iter().any(|(saved, _)| *saved == path) {
            files.push((path, None));
        }
    }
    files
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

pub(super) use crate::adapters::describe;

#[cfg(test)]
mod tests;
