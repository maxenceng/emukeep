use std::fs;
use std::path::{Path, PathBuf};

use crate::import::library::Library;

#[derive(Debug)]
pub(super) struct Entry {
    pub name: String,
    pub serial: Option<String>,
    pub folder: Option<PathBuf>,
}

pub(super) fn entries(library: &Library) -> Result<Vec<Entry>, String> {
    let unreadable =
        |path: &Path, err: std::io::Error| format!("{} cannot be read: {err}", path.display());
    let mut found = Vec::new();
    for entry in fs::read_dir(&library.roms).map_err(|err| unreadable(&library.roms, err))? {
        let entry = entry.map_err(|err| unreadable(&library.roms, err))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !name.to_ascii_lowercase().ends_with(".ps4") {
            continue;
        }
        let path = entry.path();
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(unreadable(&path, err)),
        };
        if meta.is_dir() {
            found.push(Entry {
                name,
                serial: None,
                folder: fs::canonicalize(&path).ok(),
            });
        } else if meta.is_file() {
            let text = match fs::read_to_string(&path) {
                Ok(text) => Some(text.trim().to_owned()),
                Err(err) if err.kind() == std::io::ErrorKind::InvalidData => None,
                Err(err) => return Err(unreadable(&path, err)),
            };
            found.push(Entry {
                name,
                serial: text,
                folder: None,
            });
        }
    }
    Ok(found)
}

pub(super) fn entry_for_installed(
    library: &Library,
    id: &str,
    game: &Path,
) -> Result<Option<String>, String> {
    let there = fs::canonicalize(game).ok();
    Ok(entries(library)?
        .into_iter()
        .find(|entry| {
            entry.serial.as_deref() == Some(id) || (entry.folder.is_some() && entry.folder == there)
        })
        .map(|entry| entry.name))
}

pub(super) fn serial_holding(library: &Library, id: &str) -> Result<Option<String>, String> {
    Ok(entries(library)?
        .into_iter()
        .find(|entry| entry.serial.as_deref() == Some(id))
        .map(|entry| entry.name))
}
