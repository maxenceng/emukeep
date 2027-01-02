use std::fs;
use std::path::{Path, PathBuf};

use crate::import::place::{Moved, free_name, move_folder};
use crate::import::undo::Journal;

pub(super) enum Stopped {
    Interrupted,
    Failed(String),
}

pub(super) fn put_new(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
    journal: &mut Journal,
) -> Result<Option<String>, Stopped> {
    match move_folder(source, destination, interrupted) {
        Moved::Done(left) => {
            journal.moved(source.to_owned(), destination.to_owned());
            Ok(left)
        }
        Moved::Interrupted => Err(Stopped::Interrupted),
        Moved::Failed(why) => Err(Stopped::Failed(why)),
    }
}

pub(super) fn put_over(
    source: &Path,
    installed: &Path,
    aside_name: &str,
    interrupted: &dyn Fn() -> bool,
    journal: &mut Journal,
) -> Result<(PathBuf, Option<String>), Stopped> {
    let parent = installed.parent().unwrap_or(Path::new("."));
    let file = installed
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let staged = parent.join(free_name(parent, &format!(".{file}.emukeep-new")));
    let left = put_new(source, &staged, interrupted, journal)?;
    let aside = parent.join(free_name(parent, aside_name));
    let swapped = fs::rename(installed, &aside)
        .map(|()| journal.moved(installed.to_owned(), aside.clone()))
        .and_then(|()| fs::rename(&staged, installed))
        .map(|()| journal.moved(staged.clone(), installed.to_owned()));
    match swapped {
        Ok(()) => Ok((aside, left)),
        Err(err) => Err(Stopped::Failed(format!(
            "it cannot replace {}: {err}",
            installed.display()
        ))),
    }
}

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
