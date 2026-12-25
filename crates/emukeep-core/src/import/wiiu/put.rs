//! Putting a title's folder in place, whole or not at all: a new one is moved to its destination,
//! one that replaces an installed folder is first brought beside it, so what can take long is done
//! before the installed one is touched, and the installed one is set aside, not deleted. What each
//! step did is kept in a [`Journal`], which the caller undoes when a later step fails.

use std::fs;
use std::path::{Path, PathBuf};

use crate::import::place::{Moved, free_name, move_folder};
use crate::import::undo::Journal;

/// Why a folder was not put in place.
pub(super) enum Stopped {
    Interrupted,
    Failed(String),
}

/// Moves the folder `source` to `destination`, which is not there yet, noting it in `journal`.
pub(super) fn put_new(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
    journal: &mut Journal,
) -> Result<(), Stopped> {
    match move_folder(source, destination, interrupted) {
        Moved::Done => {
            journal.moved(source.to_owned(), destination.to_owned());
            Ok(())
        }
        Moved::Interrupted => Err(Stopped::Interrupted),
        Moved::Failed(why) => Err(Stopped::Failed(why)),
    }
}

/// Puts the folder `source` where the folder `installed` is, which is set aside as `aside_name`
/// (made free beside it) and returned.
pub(super) fn put_over(
    source: &Path,
    installed: &Path,
    aside_name: &str,
    interrupted: &dyn Fn() -> bool,
    journal: &mut Journal,
) -> Result<PathBuf, Stopped> {
    let parent = installed.parent().unwrap_or(Path::new("."));
    let file = installed
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    // A staging folder left by a run that was killed may hold the only copy of a download, so a
    // free name is taken beside it rather than clearing it.
    let staged = parent.join(free_name(parent, &format!(".{file}.emukeep-new")));
    put_new(source, &staged, interrupted, journal)?;
    let aside = parent.join(free_name(parent, aside_name));
    let swapped = fs::rename(installed, &aside)
        .map(|()| journal.moved(installed.to_owned(), aside.clone()))
        .and_then(|()| fs::rename(&staged, installed))
        .map(|()| journal.moved(staged.clone(), installed.to_owned()));
    match swapped {
        Ok(()) => Ok(aside),
        Err(err) => Err(Stopped::Failed(format!(
            "it cannot replace {}: {err}",
            installed.display()
        ))),
    }
}

/// Makes `folder` and the folders above it that are not there, noting each in `journal`.
pub(super) fn make_folders(folder: &Path, journal: &mut Journal) -> Result<(), String> {
    let mut missing = Vec::new();
    for ancestor in folder.ancestors() {
        if ancestor.is_dir() {
            break;
        }
        missing.push(ancestor);
    }
    for one in missing.into_iter().rev() {
        fs::create_dir(one).map_err(|err| format!("{} cannot be made: {err}", one.display()))?;
        journal.made_dir(one.to_owned());
    }
    Ok(())
}

/// The entry of `folder` called `name` in any case, which is how Cemu reads the names of its
/// folders, so a title installed by another tool in capitals is found and not installed twice.
/// An entry that cannot be listed is the reason.
pub(super) fn entry_named(folder: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let unreadable = |err: std::io::Error| format!("{} cannot be read: {err}", folder.display());
    let exact = folder.join(name);
    if exact.symlink_metadata().is_ok() {
        return Ok(Some(exact));
    }
    let listing = match fs::read_dir(folder) {
        Ok(listing) => listing,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(unreadable(err)),
    };
    for entry in listing {
        let entry = entry.map_err(unreadable)?;
        if entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(name)
        {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}
