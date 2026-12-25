//! An image file: into ES-DE's `wiiu` folder, unless a file of its name and size is there.

use std::fs;
use std::path::Path;

use super::{Job, fail, name_of};
use crate::import::pass::Found;
use crate::import::place::{Moved, free_name, move_file};

impl Job<'_> {
    pub(super) fn image(&self, path: &Path) -> Vec<Found> {
        let name = name_of(path);
        let folder = match &self.facts().rom.roms {
            Ok(folder) if folder.is_dir() => folder.clone(),
            Ok(folder) => {
                return vec![fail(
                    path,
                    format!("ES-DE's wiiu folder {} was not found", folder.display()),
                )];
            }
            Err(why) => return vec![fail(path, why.clone())],
        };
        match same_name_and_size(&folder, path, &name) {
            Ok(true) => {
                return vec![Found::AlreadyInLibrary(format!(
                    "{name} (a file of that name and size is in the library)"
                ))];
            }
            Ok(false) => {}
            Err(why) => return vec![fail(path, why)],
        }
        let placed = free_name(&folder, &name);
        match move_file(path, &folder.join(&placed), self.interrupted) {
            Moved::Done => vec![Found::Imported(format!(
                "imported {placed} to {}",
                folder.display()
            ))],
            Moved::Interrupted => vec![Found::Interrupted],
            Moved::Failed(why) => vec![fail(path, why)],
        }
    }
}

/// Whether `folder` holds a file called `name` of the size of `file`. A file that cannot be
/// looked at is the reason, never taken for one that is not there.
fn same_name_and_size(folder: &Path, file: &Path, name: &str) -> Result<bool, String> {
    let size = fs::metadata(file)
        .map_err(|err| format!("{} cannot be read: {err}", file.display()))?
        .len();
    match fs::metadata(folder.join(name)) {
        Ok(held) => Ok(held.is_file() && held.len() == size),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!(
            "{} cannot be read: {err}",
            folder.join(name).display()
        )),
    }
}
