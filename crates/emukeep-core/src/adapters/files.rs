//! Listing what a folder of an emulator's holds, for the adapters that find files in it.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// The files in `dir` whose extension is `extension`, in name order; none when it is not there.
pub(super) fn with_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension() == Some(OsStr::new(extension)))
        .collect();
    files.sort();
    files
}

/// The `.ini` files in `dir`, in name order; none when it is not there.
pub(super) fn ini_files(dir: &Path) -> Vec<PathBuf> {
    with_extension(dir, "ini")
}
