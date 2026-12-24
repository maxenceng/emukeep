//! What a set's merge does to disk, as steps that each know how to be undone.
//!
//! A [`Step`] carries the bytes it replaces, read before the run, so a failure partway puts
//! every file back from them and not from anything decoded. [`run`] does the steps in order and,
//! when one fails or the run is interrupted, undoes the ones done, last first.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::adapters::write_file;

/// One change to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// A folder that is not there yet; its parent is.
    MakeDir(PathBuf),
    /// A file or folder to another name. Never onto something that is there.
    Move { from: PathBuf, to: PathBuf },
    /// A new file; refused when the path is taken.
    Create { path: PathBuf, bytes: Vec<u8> },
    /// A file's bytes, with the bytes it was read with: refused when it no longer holds them.
    Replace {
        path: PathBuf,
        bytes: Vec<u8>,
        original: Vec<u8>,
    },
    /// A file, with the bytes it was read with.
    Delete { path: PathBuf, original: Vec<u8> },
    /// A folder with nothing in it.
    RemoveDir(PathBuf),
    /// A copy kept before something is renamed; the folders it goes in are made.
    Backup { from: PathBuf, to: PathBuf },
}

impl Step {
    /// The step as a line of a dry run.
    pub fn describe(&self) -> String {
        let show = |path: &Path| path.display().to_string();
        match self {
            Self::MakeDir(path) => format!("make folder {}", show(path)),
            Self::Move { from, to } => format!("move {} to {}", show(from), show(to)),
            Self::Create { path, .. } => format!("write {}", show(path)),
            Self::Replace { path, .. } => format!("rewrite {}", show(path)),
            Self::Delete { path, .. } => format!("delete {}", show(path)),
            Self::RemoveDir(path) => format!("remove empty folder {}", show(path)),
            Self::Backup { from, to } => format!("copy {} to {}", show(from), show(to)),
        }
    }

    fn apply(&self) -> io::Result<()> {
        match self {
            Self::MakeDir(path) => fs::create_dir(path),
            Self::Move { from, to } => {
                refuse_taken(to)?;
                fs::rename(from, to)
            }
            Self::Create { path, bytes } => create(path, bytes),
            Self::Replace {
                path,
                bytes,
                original,
            } => {
                if fs::read(path)? != *original {
                    return Err(io::Error::other(format!(
                        "{} changed since it was read",
                        path.display()
                    )));
                }
                write_file(path, bytes, false)
            }
            Self::Delete { path, original } => {
                if fs::read(path)? != *original {
                    return Err(io::Error::other(format!(
                        "{} changed since it was read",
                        path.display()
                    )));
                }
                fs::remove_file(path)
            }
            Self::RemoveDir(path) => fs::remove_dir(path),
            Self::Backup { from, to } => {
                refuse_taken(to)?;
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent)?;
                }
                // The path was free: a copy that fails partway leaves nothing behind.
                fs::copy(from, to).map(|_| ()).inspect_err(|_| {
                    let _ = fs::remove_file(to);
                })
            }
        }
    }

    fn undo(&self) -> io::Result<()> {
        match self {
            Self::MakeDir(path) => fs::remove_dir(path),
            Self::Move { from, to } => fs::rename(to, from),
            Self::Create { path, .. } => fs::remove_file(path),
            Self::Replace { path, original, .. } => write_file(path, original, false),
            Self::Delete { path, original } => create(path, original),
            Self::RemoveDir(path) => fs::create_dir(path),
            Self::Backup { to, .. } => fs::remove_file(to),
        }
    }
}

fn refuse_taken(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is already there", path.display()),
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Writes a new file; one that fails partway is removed, as nothing was there before it.
fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
}

/// Why a run of steps stopped, and what it left.
#[derive(Debug, PartialEq, Eq)]
pub struct Stopped {
    pub why: String,
    /// What could not be put back, each as a line: empty when the run is undone whole.
    pub not_restored: Vec<String>,
}

/// Does `steps` in order. When one fails, or `interrupted` says so before one starts, the steps
/// done are undone, last first, and the run says why it stopped.
pub fn run(steps: &[Step], interrupted: &dyn Fn() -> bool) -> Result<(), Stopped> {
    for (done, step) in steps.iter().enumerate() {
        let why = if interrupted() {
            Some("interrupted".to_owned())
        } else {
            step.apply()
                .err()
                .map(|err| format!("{}: {err}", step.describe()))
        };
        if let Some(why) = why {
            let not_restored = steps[..done]
                .iter()
                .rev()
                .filter_map(|step| {
                    step.undo()
                        .err()
                        .map(|err| format!("could not undo ({}): {err}", step.describe()))
                })
                .collect();
            return Err(Stopped { why, not_restored });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
