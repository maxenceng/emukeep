use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::adapters::{AdapterError, Earlier, GameFiles, Unsupported};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedFolder {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub scratch: PathBuf,
}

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

fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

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
    pub fn place(&self) -> Result<Placed, AdapterError> {
        let name = self
            .destination
            .file_name()
            .ok_or_else(|| io_error(&self.destination, &io::Error::other("not a folder")))?;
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
    pub fn undo(self) -> Result<(), AdapterError> {
        remove(&self.destination).map_err(|err| io_error(&self.destination, &err))?;
        match self.aside {
            Some(old) => {
                fs::rename(&old, &self.destination).map_err(|err| io_error(&self.destination, &err))
            }
            None => Ok(()),
        }
    }

    pub fn commit(self) {
        if let Some(old) = self.aside {
            let _ = remove(&old);
        }
    }
}

#[cfg(test)]
mod tests;
