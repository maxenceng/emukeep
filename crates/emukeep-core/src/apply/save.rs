//! Saving what was staged, and putting every file back when one save fails or a value does not
//! read back as staged.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::stage::{Staged, StagedInstall};
use crate::adapters::{Adapter, OpenFile};

/// A file as it was before the run, in memory: `None` when there was none.
struct Backup {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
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
    let saved: Vec<&OpenFile> = staged
        .installs
        .iter()
        .flat_map(StagedInstall::changed)
        .collect();
    let paths: Vec<&Path> = saved
        .iter()
        .map(|file| file.path.as_path())
        .chain(staged.placements.iter().map(|p| p.destination.as_path()))
        .collect();
    let mut backups = Vec::new();
    for path in paths {
        // Taken before anything is written, so a file that cannot be read stops the target
        // with nothing to put back.
        backups.push(backup(path).map_err(Unsaved::Refused)?);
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
    Ok(())
}

/// Whether a read or a removal failed because there is no such file: a path under a file has none
/// either.
pub(super) fn absent(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn backup(path: &Path) -> Result<Backup, String> {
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
    Ok(Backup {
        path: path.to_owned(),
        bytes,
    })
}

/// `reason`, after the files in `written` are put back from their backups.
fn failed(written: &[Backup], reason: &str) -> String {
    let mut stuck = Vec::new();
    for backup in written.iter().rev() {
        let restored = match &backup.bytes {
            Some(bytes) => fs::write(&backup.path, bytes),
            None => fs::remove_file(&backup.path)
                .or_else(|err| if absent(&err) { Ok(()) } else { Err(err) }),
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
