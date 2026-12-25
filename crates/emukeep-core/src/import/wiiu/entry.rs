//! ES-DE's `wiiu` folder as the importer sees it: the `.wiiu` files in it, each a text file
//! holding a base title id that `cemu -t` starts, so a game that has one is not given a second.

use std::fs;
use std::path::Path;

use crate::adapters::WiiuTitleId;
use crate::import::library::Library;

/// The name of the `.wiiu` file in the folder that holds `id`. One that is there but cannot be
/// opened is refused, as it may be the game's: taking it for no entry would list the game twice.
pub(super) fn holding(library: &Library, id: &WiiuTitleId) -> Result<Option<String>, String> {
    let unreadable =
        |path: &Path, err: std::io::Error| format!("{} cannot be read: {err}", path.display());
    for entry in fs::read_dir(&library.roms).map_err(|err| unreadable(&library.roms, err))? {
        let entry = entry.map_err(|err| unreadable(&library.roms, err))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !name.to_ascii_lowercase().ends_with(".wiiu") {
            continue;
        }
        let path = entry.path();
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            // A link that leads nowhere is no entry of anything.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(unreadable(&path, err)),
        };
        if !meta.is_file() {
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(text) if text.trim().eq_ignore_ascii_case(id.as_str()) => return Ok(Some(name)),
            Ok(_) => {}
            // Bytes that are no text hold no title id.
            Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {}
            Err(err) => return Err(unreadable(&path, err)),
        }
    }
    Ok(None)
}
