use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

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

pub(super) fn ini_files(dir: &Path) -> Vec<PathBuf> {
    with_extension(dir, "ini")
}
