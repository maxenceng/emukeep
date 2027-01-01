use std::fs;
use std::path::{Path, PathBuf};

use super::iso::Iso;
use crate::adapters::{Serial, SerialForm};
use crate::import::library::Library;
use crate::import::sfo::Sfo;

pub(super) const BY_SERIAL: &str = "RPCS3 Game Serial (Standalone)";
pub(super) const BY_FOLDER: &str = "RPCS3 Directory (Standalone)";
pub(super) const BY_IMAGE: &str = "RPCS3 ISO (Standalone)";

#[derive(Debug)]
pub(super) struct Entry {
    pub name: String,
    pub serial: String,
    pub leads_to: Option<PathBuf>,
}

pub(super) fn entries(library: &Library) -> Result<Vec<Entry>, String> {
    let unreadable =
        |err: std::io::Error| format!("{} cannot be read: {err}", library.roms.display());
    let mut found = Vec::new();
    for entry in fs::read_dir(&library.roms).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let link = fs::read_link(&path).ok().map(|to| match to.is_absolute() {
            true => to,
            false => library.roms.join(to),
        });
        let serial = if lower.ends_with(".ps3") {
            if path.is_dir() {
                for inside in FOLDER_SFOS {
                    readable(&path.join(inside))?;
                }
                folder_serial(&path)
            } else {
                readable(&path)?;
                fs::read_to_string(&path)
                    .ok()
                    .map(|text| text.trim().to_owned())
                    .filter(|id| Serial::parse(SerialForm::Ps3, id).is_some())
            }
        } else if lower.ends_with(".iso") {
            readable(&path)?;
            image_serial(&path)
        } else {
            None
        };
        if let Some(serial) = serial {
            found.push(Entry {
                name,
                serial,
                leads_to: link,
            });
        }
    }
    Ok(found)
}

pub(super) fn entry_for(library: &Library, id: &str) -> Result<Option<Entry>, String> {
    Ok(entries(library)?
        .into_iter()
        .find(|entry| entry.serial == id))
}

pub(super) fn entry_for_installed(
    library: &Library,
    id: &str,
    game: &Path,
) -> Result<Option<Entry>, String> {
    let same = |to: &Path| match (fs::canonicalize(to), fs::canonicalize(game)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    Ok(entries(library)?
        .into_iter()
        .find(|entry| match &entry.leads_to {
            Some(to) => same(to),
            None => entry.serial == id,
        }))
}

const FOLDER_SFOS: [&str; 2] = ["PS3_GAME/PARAM.SFO", "PARAM.SFO"];

fn readable(path: &Path) -> Result<(), String> {
    match fs::File::open(path) {
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{} cannot be read: {err}", path.display())),
    }
}

pub(super) fn folder_serial(folder: &Path) -> Option<String> {
    FOLDER_SFOS
        .iter()
        .find_map(|inside| Sfo::read(&folder.join(inside)).ok())
        .and_then(|sfo| sfo.title_id().map(str::to_owned))
}

pub(super) fn image_serial(image: &Path) -> Option<String> {
    let bytes = Iso::open(image)
        .ok()?
        .read("PS3_GAME/PARAM.SFO", 64 * 1024)
        .ok()??;
    Sfo::parse(&bytes).ok()?.title_id().map(str::to_owned)
}
