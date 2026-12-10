//! Applying native entries to a target's files, through its adapter.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::adapter::{Adapter, AdapterError, Install};
use crate::intent::{NativeEntry, Setting};

/// What applying wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// The files whose bytes changed. A file the entries already held is not rewritten.
    pub written: Vec<PathBuf>,
}

/// Makes `install`'s files hold what `entries` say.
///
/// Entries of other targets are ignored, and so is their scope: the caller passes the entries
/// that apply. A file that is missing, refused by its codec or refused by an edit stops the whole
/// target before anything is written. Each file is then replaced on its own, so a write that
/// fails after another succeeded leaves the earlier file written; the error names the one that
/// failed. This does not check whether the target runs: the caller does, with
/// [`Adapter::is_running`].
pub fn apply_entries(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[NativeEntry],
) -> Result<Applied, AdapterError> {
    let mut files: Vec<(String, Vec<&NativeEntry>)> = Vec::new();
    for entry in entries.iter().filter(|e| e.target == adapter.target()) {
        match files.iter_mut().find(|(file, _)| *file == entry.key.file) {
            Some((_, group)) => group.push(entry),
            None => files.push((entry.key.file.clone(), vec![entry])),
        }
    }
    // Open every file before any is written, so a missing one stops the target with no write.
    let mut open = Vec::new();
    for (file, _) in &files {
        open.push(adapter.open(install, file)?);
    }
    for (file, (_, group)) in open.iter_mut().zip(&files) {
        for entry in group {
            match &entry.setting {
                Setting::Set(value) => file.codec.set(&entry.key, value)?,
                Setting::Unset => file.codec.unset(&entry.key)?,
            }
        }
    }
    let mut applied = Applied::default();
    for file in open.iter().filter(|file| file.changed()) {
        write(&file.path, file.codec.render()).map_err(|err| AdapterError::Io {
            path: file.path.clone(),
            message: err.to_string(),
        })?;
        applied.written.push(file.path.clone());
    }
    Ok(applied)
}

/// Replaces `path` with `text` through a sibling file renamed over it, so a crash leaves the old
/// file or the new one and the file keeps its permissions. A symlinked config (one kept on an SD
/// card, say) is written through: the file it points at is replaced and the link stays.
fn write(path: &Path, text: &str) -> io::Result<()> {
    let path = &fs::canonicalize(path)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file"))?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(name);
    temp_name.push(".emukeep-tmp");
    let temp = path.with_file_name(temp_name);
    let result = fs::write(&temp, text)
        .and_then(|()| fs::set_permissions(&temp, fs::metadata(path)?.permissions()))
        .and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        // Best effort: the error that matters is the one being returned.
        let _ = fs::remove_file(&temp);
    }
    result
}
