//! ES-DE's `ps4` folder as the importer sees it: which entries are there (a serial file holding a
//! title id, or a `.ps4` link that leads to a game's folder), so a game that has one is not given
//! a second.

use std::fs;
use std::path::{Path, PathBuf};

use crate::import::library::Library;

/// An entry of the folder.
#[derive(Debug)]
pub(super) struct Entry {
    pub name: String,
    /// The title id a serial file holds.
    pub serial: Option<String>,
    /// The folder a `.ps4` link leads to.
    pub folder: Option<PathBuf>,
}

/// Every `.ps4` entry of the folder. One that is there but cannot be opened is refused, as it may
/// be the game's: taking it for no entry would list the game twice. One that leads nowhere is no
/// entry of anything.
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
                // Bytes that are no text are no serial.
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

/// The name of the entry for the game `id` installed at `game`: a serial file holding its id, or
/// a `.ps4` link that leads to that folder.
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

/// The name of a serial file that holds `id`, wherever its game is.
pub(super) fn serial_holding(library: &Library, id: &str) -> Result<Option<String>, String> {
    Ok(entries(library)?
        .into_iter()
        .find(|entry| entry.serial.as_deref() == Some(id))
        .map(|entry| entry.name))
}
