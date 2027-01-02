use std::fs;
use std::path::{Path, PathBuf};

use crate::import::undo::Journal;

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
