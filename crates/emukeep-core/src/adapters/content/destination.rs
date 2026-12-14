//! What a global content file is, before it is placed: a file inside the intent's `files/`.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::adapters::AdapterError;

/// `relative`, a path under `files` (the intent's `files/`) with its `./` left out, once it is
/// known to name a file inside it: a path that climbs out of `files/`, or names a folder or
/// nothing there, is refused. The file's place under the target's content folder is the path this
/// returns.
pub(in crate::adapters) fn inside(files: &Path, relative: &Path) -> Result<PathBuf, AdapterError> {
    // `./` is allowed in a `place` entry; it names the same file without it.
    let relative: PathBuf = relative
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();
    let source = files.join(&relative);
    let stays_under_files = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    if !stays_under_files || relative.as_os_str().is_empty() {
        return Err(AdapterError::Io {
            path: source,
            message: "a content file is a path inside files/".to_owned(),
        });
    }
    if !source.is_file() {
        return Err(AdapterError::Io {
            path: source,
            message: "is not a file".to_owned(),
        });
    }
    Ok(relative)
}

/// Copies `source` to `destination`, making its folders, and replaces what is there: through a
/// copy beside it that is renamed over it, so a file is whole or not there, and a symlink at the
/// destination is replaced by the file, never written through into what it points at.
pub(in crate::adapters) fn copy_over(
    source: &Path,
    destination: &Path,
) -> Result<(), AdapterError> {
    let io_error = |path: &Path, err: io::Error| AdapterError::Io {
        path: path.to_owned(),
        message: err.to_string(),
    };
    let (Some(parent), Some(name)) = (destination.parent(), destination.file_name()) else {
        return Err(AdapterError::Io {
            path: destination.to_owned(),
            message: "not a file".to_owned(),
        });
    };
    fs::create_dir_all(parent).map_err(|err| io_error(parent, err))?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(name);
    temp_name.push(".emukeep-tmp");
    let temp = parent.join(temp_name);
    let copied = fs::copy(source, &temp)
        .map_err(|err| io_error(&temp, err))
        .and_then(|_| fs::rename(&temp, destination).map_err(|err| io_error(destination, err)));
    if copied.is_err() {
        // Best effort: the error that matters is the one being returned.
        let _ = fs::remove_file(&temp);
    }
    copied
}
