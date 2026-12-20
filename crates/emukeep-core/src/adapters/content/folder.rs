//! A folder of content placed whole, such as an Eden mod: what the destination holds is what the
//! source holds, and nothing else.
//!
//! A copy is made beside the destination and renamed over it, and what was there is renamed
//! aside first, so the destination is the old folder or the new one and a failed placement puts
//! the old one back. A symlink at the destination is moved aside as the link it is, so what it
//! points at is never written. The folders beside it are never read or changed.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::adapters::{AdapterError, Earlier, GameFiles, Unsupported};

/// A folder of the intent's `files/` to place as a folder, staged: nothing is copied until
/// [`PlacedFolder::place`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedFolder {
    /// The folder in `files/`.
    pub source: PathBuf,
    /// Where the target reads it from. A folder that is there is replaced.
    pub destination: PathBuf,
    /// A folder on the same filesystem, for the copy and for the folder it replaces until the
    /// run is done. The target must not read a dot-folder there as content: Eden's `load` is
    /// one, as Eden reads only the folders named by a title id in it.
    pub scratch: PathBuf,
}

/// A folder placed whose old one is kept aside until the run is done.
#[derive(Debug)]
pub struct Placed {
    destination: PathBuf,
    aside: Option<PathBuf>,
}

fn io_error(path: &Path, err: &io::Error) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: err.to_string(),
    }
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Removes a folder, a file or a link, whichever `path` is, without following a link.
fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Whether `destination` is a real folder holding exactly the files of `source`, with the same
/// bytes. A link at `destination` is not one, whatever it points at.
pub fn holds(source: &Path, destination: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(destination) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(false),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    }
    let names = |dir: &Path| -> io::Result<Vec<std::ffi::OsString>> {
        let mut names = fs::read_dir(dir)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    };
    let wanted = names(source)?;
    if wanted != names(destination)? {
        return Ok(false);
    }
    for name in wanted {
        let (from, to) = (source.join(&name), destination.join(&name));
        let same = if from.is_dir() {
            holds(&from, &to)?
        } else {
            match fs::symlink_metadata(&to) {
                Ok(meta) if meta.is_file() => fs::read(&from)? == fs::read(&to)?,
                Ok(_) => false,
                Err(err) if err.kind() == io::ErrorKind::NotFound => false,
                Err(err) => return Err(err),
            }
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The folder `relative` of `source` (the intent's `files/`), once it is known to be a folder
/// inside it, and `relative` without its `./`. A path that climbs out is refused with `outside`
/// as the reason, and what is there but is not a folder with `not_a_folder`.
pub(in crate::adapters) fn source_folder(
    source: &Path,
    relative: &Path,
    outside: &str,
    not_a_folder: &'static str,
) -> Result<(PathBuf, PathBuf), AdapterError> {
    let relative: PathBuf = relative
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();
    let from = source.join(&relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    if !inside || relative.as_os_str().is_empty() {
        return Err(AdapterError::Io {
            path: from,
            message: outside.to_owned(),
        });
    }
    if !from.is_dir() {
        return Err(if from.exists() {
            Unsupported { what: not_a_folder }.into()
        } else {
            AdapterError::Io {
                path: from,
                message: "is not a folder".to_owned(),
            }
        });
    }
    Ok((from, relative))
}

/// Stages the folder `from` to be placed for `game` as `destination`, as [`stage_once`] does.
/// Another folder there is a conflict naming both: only one of them could be kept.
pub(in crate::adapters) fn stage_folder(
    target: &str,
    game: &str,
    files: &mut GameFiles,
    from: PathBuf,
    destination: PathBuf,
    scratch: &Path,
) -> Result<(), AdapterError> {
    let staged = PlacedFolder {
        source: from.clone(),
        destination: destination.clone(),
        scratch: scratch.to_owned(),
    };
    match stage_once(&mut files.folders, &mut files.held, staged)? {
        None => Ok(()),
        Some(known) => Err(AdapterError::ContentConflict {
            target: target.to_owned(),
            game: game.to_owned(),
            source: from,
            with: Box::new(Earlier::Folder(known.into())),
            destination,
        }),
    }
}

/// Adds `folder` to `folders`, the ones to place, or to `held` when its destination holds the same
/// files already. One the run already has for that destination is the same when it holds the same
/// files. Otherwise nothing is added, and the source of the folder that is there is returned.
pub(in crate::adapters) fn stage_once(
    folders: &mut Vec<PlacedFolder>,
    held: &mut Vec<PlacedFolder>,
    folder: PlacedFolder,
) -> Result<Option<PathBuf>, AdapterError> {
    let io_error = |path: &Path, err: io::Error| AdapterError::Io {
        path: path.to_owned(),
        message: err.to_string(),
    };
    if let Some(known) = folders
        .iter()
        .chain(held.iter())
        .find(|known| known.destination == folder.destination)
    {
        let same =
            holds(&known.source, &folder.source).map_err(|err| io_error(&folder.source, err))?;
        return Ok((!same).then(|| known.source.clone()));
    }
    if holds(&folder.source, &folder.destination)
        .map_err(|err| io_error(&folder.destination, err))?
    {
        held.push(folder);
    } else {
        folders.push(folder);
    }
    Ok(None)
}

/// Copies the files and folders of `from` into `to`, which is made. A link in `from` is copied as
/// what it points at.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

impl PlacedFolder {
    /// Makes `destination` hold what `source` holds. The folder it replaces is kept aside, in
    /// [`Placed`], until [`Placed::commit`]; [`Placed::undo`] puts it back.
    pub fn place(&self) -> Result<Placed, AdapterError> {
        let name = self
            .destination
            .file_name()
            .ok_or_else(|| io_error(&self.destination, &io::Error::other("not a folder")))?;
        // Named after the folder holding the destination too, so two placements of folders of
        // the same name in one run (one mod in two games) never share a name in the scratch.
        let holder = self
            .destination
            .parent()
            .and_then(Path::file_name)
            .unwrap_or_default();
        let tagged = |tag: &str| {
            let mut tagged = std::ffi::OsString::from(".");
            tagged.push(holder);
            tagged.push("-");
            tagged.push(name);
            tagged.push(tag);
            self.scratch.join(tagged)
        };
        let (new, old) = (tagged(".emukeep-new"), tagged(".emukeep-old"));
        let parent = self.destination.parent().unwrap_or(Path::new(""));
        fs::create_dir_all(&self.scratch).map_err(|err| io_error(&self.scratch, &err))?;
        fs::create_dir_all(parent).map_err(|err| io_error(parent, &err))?;
        // What a crashed run left under these names is ours.
        for stale in [&new, &old] {
            remove(stale).map_err(|err| io_error(stale, &err))?;
        }
        if let Err(err) = copy_tree(&self.source, &new) {
            let _ = remove(&new);
            return Err(io_error(&self.source, &err));
        }
        let aside = if exists(&self.destination) {
            if let Err(err) = fs::rename(&self.destination, &old) {
                let _ = remove(&new);
                return Err(io_error(&self.destination, &err));
            }
            Some(old.clone())
        } else {
            None
        };
        if let Err(err) = fs::rename(&new, &self.destination) {
            if let Some(old) = &aside {
                let _ = fs::rename(old, &self.destination);
            }
            let _ = remove(&new);
            return Err(io_error(&self.destination, &err));
        }
        Ok(Placed {
            destination: self.destination.clone(),
            aside,
        })
    }
}

impl Placed {
    /// Puts back what the placement replaced: the old folder or link, or nothing when there was
    /// none.
    pub fn undo(self) -> Result<(), AdapterError> {
        remove(&self.destination).map_err(|err| io_error(&self.destination, &err))?;
        match self.aside {
            Some(old) => {
                fs::rename(&old, &self.destination).map_err(|err| io_error(&self.destination, &err))
            }
            None => Ok(()),
        }
    }

    /// Drops what the placement replaced, once the run does not need it back. What cannot be
    /// removed stays under the scratch folder, where the target does not read it.
    pub fn commit(self) {
        if let Some(old) = self.aside {
            let _ = remove(&old);
        }
    }
}

#[cfg(test)]
mod tests;
