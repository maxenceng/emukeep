//! Saving what was staged, and putting every file back when one save fails or a value does not
//! read back as staged.

use std::collections::HashSet;
use std::path::Path;

use super::stage::{Staged, StagedInstall};
use crate::adapters::restore::{Backup, backup, failed};
use crate::adapters::{Adapter, OpenFile};

/// Why a target's files were not saved.
pub(super) enum Unsaved {
    /// A file could not be read before the first write, so nothing was written.
    Refused(String),
    /// A save, a read-back or a placement failed after something was written, and what was
    /// written is put back where it could be; the reason names any file that could not be.
    Failed(String),
}

/// Saves every changed file of `staged`, reopens each and checks the keys read back as staged,
/// then places the global content from `files`. When a save, a read-back or a placement fails,
/// everything written is put back first, from the bytes taken before the first write.
pub(super) fn save(adapter: &dyn Adapter, staged: &Staged, files: &Path) -> Result<(), Unsaved> {
    // Installs that share a file each stage it: a copy that repeats the one saved last at its path
    // is saved once, so a shared config is written once and not once per install.
    let mut saved: Vec<&OpenFile> = Vec::new();
    for file in staged.installs.iter().flat_map(StagedInstall::changed) {
        let repeats = saved
            .iter()
            .rfind(|done| done.path == file.path)
            .is_some_and(|done| done.codec.render() == file.codec.render());
        if !repeats {
            saved.push(file);
        }
    }
    // A saved config is written through a symlink; a placement, and a content file, replace one.
    let paths: Vec<(&Path, bool)> = saved
        .iter()
        .map(|file| (file.path.as_path(), file.codec.is_content()))
        .chain(
            staged
                .placements
                .iter()
                .map(|p| (p.destination.as_path(), true)),
        )
        .collect();
    let mut backups = Vec::new();
    for (path, replaced_link) in paths {
        // Taken before anything is written, so a file that cannot be read stops the target
        // with nothing to put back.
        backups.push(backup(path, replaced_link).map_err(Unsaved::Refused)?);
    }
    for (index, file) in saved.iter().enumerate() {
        // A save is a rename over the file, so the one that fails has changed nothing.
        file.save()
            .map_err(|err| Unsaved::Failed(failed(&backups[..index], &err.to_string())))?;
    }
    for install in &staged.installs {
        read_back(adapter, install)
            .map_err(|reason| Unsaved::Failed(failed(&backups[..saved.len()], &reason)))?;
    }
    for (index, placement) in staged.placements.iter().enumerate() {
        // A copy is not atomic: the one that fails may have left part of a file.
        adapter
            .place_content(files, &placement.relative)
            .map_err(|err| {
                Unsaved::Failed(failed(&backups[..=saved.len() + index], &err.to_string()))
            })?;
    }
    place_folders(staged, &backups)
}

/// Places the folders staged, after everything else, and puts back every folder placed and every
/// file written when one fails. Installs that share a data folder stage the same folder each: it is
/// placed once, as a second placement would take the first one's for the user's own.
fn place_folders(staged: &Staged, backups: &[Backup]) -> Result<(), Unsaved> {
    let mut placed = Vec::new();
    let mut seen = HashSet::new();
    for folder in staged.installs.iter().flat_map(StagedInstall::folders) {
        if !seen.insert(&folder.destination) {
            continue;
        }
        match folder.place() {
            Ok(done) => placed.push(done),
            Err(err) => {
                let mut stuck = String::new();
                for done in placed.into_iter().rev() {
                    if let Err(undo) = done.undo() {
                        stuck.push_str(&format!("; {undo} could not be put back"));
                    }
                }
                return Err(Unsaved::Failed(format!(
                    "{}{stuck}",
                    failed(backups, &err.to_string())
                )));
            }
        }
    }
    for done in placed {
        done.commit();
    }
    Ok(())
}

/// Reopens each saved settings file of `install` and compares each staged key with what the file
/// now reads, and each file a layout wrote with the text staged.
fn read_back(adapter: &dyn Adapter, install: &StagedInstall) -> Result<(), String> {
    for expected in &install.expected {
        let Some(staged) = install.staged_file(expected) else {
            continue;
        };
        let reopened = install.reopen(adapter, expected)?;
        for key in &expected.keys {
            let read = |file: &OpenFile| file.codec.get(key).map_err(|err| err.to_string());
            let (wanted, found) = (read(staged)?, read(&reopened)?);
            if wanted != found {
                return Err(format!(
                    "{} reads {key} as {found:?} after saving, not {wanted:?}: the file changed under emukeep or its codec did not keep the value",
                    expected.path.display()
                ));
            }
        }
    }
    for path in &install.layout_files {
        let Some(staged) = install.changed().filter(|file| file.path == *path).last() else {
            continue;
        };
        let found = std::fs::read_to_string(path)
            .map_err(|err| format!("{} could not be read after saving: {err}", path.display()))?;
        if found != staged.codec.render() {
            return Err(format!(
                "{} reads differently after saving than what was staged: the file changed under emukeep or its codec did not keep what was written",
                path.display()
            ));
        }
    }
    Ok(())
}
