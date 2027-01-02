use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use super::numbered::numbered;
use super::pass::SCRATCH_PREFIX;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::import) enum Moved {
    Done(Option<String>),
    Interrupted,
    Failed(String),
}

pub(in crate::import) fn free_name(folder: &Path, name: &str) -> String {
    (1..)
        .map(|attempt| numbered(name, attempt))
        .find(|candidate| folder.join(candidate).symlink_metadata().is_err())
        .unwrap_or_else(|| name.to_owned())
}

pub(in crate::import) fn move_file(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Moved {
    match fs::rename(source, destination) {
        Ok(()) => Moved::Done(None),
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_then_remove(source, destination, interrupted)
        }
        Err(err) => Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        )),
    }
}

pub(in crate::import) fn move_back(now: &Path, was: &Path) -> Result<Option<String>, String> {
    match fs::rename(now, was) {
        Ok(()) => Ok(None),
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => copy_back(now, was),
        Err(err) => Err(format!("it cannot be moved to {}: {err}", was.display())),
    }
}

fn copy_back(now: &Path, was: &Path) -> Result<Option<String>, String> {
    let partial = was.with_file_name(format!("{SCRATCH_PREFIX}{}.partial", file_name(was)));
    let copied = clear(&partial).and_then(|()| {
        if now.symlink_metadata()?.is_dir() {
            copy_tree(now, &partial, &|| false)
        } else {
            copy(now, &partial, &|| false)
        }
    });
    if let Err(err) = copied.and_then(|_| fs::rename(&partial, was)) {
        let _ = clear(&partial);
        return Err(format!("it cannot be copied to {}: {err}", was.display()));
    }
    remove_under(now, &partial_of(now), was)
}

pub(in crate::import) fn move_folder(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Moved {
    match fs::rename(source, destination) {
        Ok(()) => Moved::Done(None),
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_folder_then_remove(source, destination, interrupted)
        }
        Err(err) => Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        )),
    }
}

fn copy_folder_then_remove(
    source: &Path,
    destination: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Moved {
    through_partial(source, destination, |partial| {
        copy_tree(source, partial, interrupted)
    })
}

fn through_partial(
    source: &Path,
    destination: &Path,
    copy_to: impl FnOnce(&Path) -> std::io::Result<bool>,
) -> Moved {
    let partial = partial_of(destination);
    if let Err(err) = clear(&partial) {
        return Moved::Failed(format!(
            "the partial copy {} an earlier run left cannot be removed: {err}",
            partial.display()
        ));
    }
    match copy_to(&partial) {
        Ok(true) => {}
        Ok(false) => {
            let _ = clear(&partial);
            return Moved::Interrupted;
        }
        Err(err) => {
            let _ = clear(&partial);
            return Moved::Failed(format!(
                "it cannot be copied to {}: {err}",
                destination.display()
            ));
        }
    }
    if let Err(err) = fs::rename(&partial, destination) {
        let _ = clear(&partial);
        return Moved::Failed(format!(
            "it cannot be moved to {}: {err}",
            destination.display()
        ));
    }
    match remove_copied(source, destination) {
        Ok(left) => Moved::Done(left),
        Err(why) => Moved::Failed(why),
    }
}

pub(in crate::import) fn remove_copied(
    source: &Path,
    copy: &Path,
) -> Result<Option<String>, String> {
    let aside = source.with_file_name(free_name(
        source.parent().unwrap_or(Path::new(".")),
        &format!("{SCRATCH_PREFIX}{}", file_name(source)),
    ));
    remove_under(source, &aside, copy)
}

fn remove_under(source: &Path, aside: &Path, copy: &Path) -> Result<Option<String>, String> {
    if let Err(err) = fs::rename(source, aside) {
        let mut why = format!(
            "it was copied to {} but its source cannot be removed: {err}",
            copy.display()
        );
        if let Err(err) = take_away(copy) {
            why = format!("{why}; the copy cannot be removed either: {err}");
        }
        return Err(why);
    }
    Ok(clear(aside).err().map(|err| {
        format!(
            "{} was moved to {}, but what is left of it cannot be removed: {}: {err}",
            source.display(),
            copy.display(),
            aside.display()
        )
    }))
}

fn take_away(copy: &Path) -> std::io::Result<()> {
    let partial = partial_of(copy);
    clear(&partial)?;
    fs::rename(copy, &partial)?;
    clear(&partial)
}

fn clear(path: &Path) -> std::io::Result<()> {
    let cleared = match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(err) => Err(err),
    };
    match cleared {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        cleared => cleared,
    }
}

fn copy_tree(source: &Path, to: &Path, interrupted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let (from, into) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        let finished = if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&from)?, &into)?;
            true
        } else if kind.is_dir() {
            copy_tree(&from, &into, interrupted)?
        } else {
            copy(&from, &into, interrupted)?
        };
        if !finished {
            return Ok(false);
        }
    }
    Ok(true)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn partial_of(destination: &Path) -> PathBuf {
    destination.with_file_name(format!(".emukeep-{}.partial", file_name(destination)))
}

fn copy_then_remove(source: &Path, destination: &Path, interrupted: &dyn Fn() -> bool) -> Moved {
    through_partial(source, destination, |partial| {
        copy(source, partial, interrupted)
    })
}

fn copy(source: &Path, to: &Path, interrupted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    let mut from = File::open(source)?;
    let mut into = File::create_new(to)?;
    let mut piece = vec![0u8; 8 << 20];
    loop {
        if interrupted() {
            return Ok(false);
        }
        let read = from.read(&mut piece)?;
        if read == 0 {
            into.sync_all()?;
            return Ok(true);
        }
        into.write_all(&piece[..read])?;
    }
}

#[cfg(test)]
mod tests;
