//! Saving what was staged, and putting every file back when one save fails or a value does not
//! read back as staged.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::stage::{Staged, StagedInstall};
use crate::adapters::{Adapter, OpenFile};

/// A file as it was before the run, in memory: `None` when there was none.
struct Backup {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
    /// What the symlink at `path` pointed at, when there was one and a placement replaces it
    /// rather than writes through it.
    link: Option<PathBuf>,
}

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

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Removes `path` when it is there.
fn remove(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|err| if absent(&err) { Ok(()) } else { Err(err) })
}

/// Whether a read or a removal failed because there is no such file: a path under a file has none
/// either.
pub(super) fn absent(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn backup(path: &Path, replaced_link: bool) -> Result<Backup, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(err) if absent(&err) => None,
        Err(err) => {
            return Err(format!(
                "{} could not be read before saving, so nothing was written: {err}",
                path.display()
            ));
        }
    };
    let link = if replaced_link {
        fs::read_link(path).ok()
    } else {
        None
    };
    Ok(Backup {
        path: path.to_owned(),
        bytes,
        link,
    })
}

/// `reason`, after the files in `written` are put back from their backups.
fn failed(written: &[Backup], reason: &str) -> String {
    let mut stuck = Vec::new();
    for backup in written.iter().rev() {
        let restored = match (&backup.link, &backup.bytes) {
            // A link the placement did not reach is still there, and what it points at was never
            // written: there is nothing to put back.
            (Some(_), _) if is_link(&backup.path) => Ok(()),
            (Some(target), _) => {
                remove(&backup.path).and_then(|()| std::os::unix::fs::symlink(target, &backup.path))
            }
            (None, Some(bytes)) => fs::write(&backup.path, bytes),
            (None, None) => remove(&backup.path),
        };
        if restored.is_err() {
            stuck.push(backup.path.display().to_string());
        }
    }
    if stuck.is_empty() {
        format!(
            "{reason}; the {} file(s) written before were restored",
            written.len()
        )
    } else {
        format!(
            "{reason}; these could not be restored and need a look: {}",
            stuck.join(", ")
        )
    }
}

/// Reopens each saved settings file of `install` and compares each staged key with what the file
/// now reads.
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
    Ok(())
}
