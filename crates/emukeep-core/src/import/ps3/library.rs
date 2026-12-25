//! ES-DE's `ps3` folder as the importer sees it: the title id of each entry already there (a serial
//! file, a `.ps3` folder or link, a disc image), the names still free, and the entries it writes: a
//! **serial file** (`<Title>.ps3` holding the serial, for a game installed into RPCS3) and a game
//! list entry with its own `<altemulator>`, so the system's `<alternativeEmulator>` is never
//! touched.

use std::fs;
use std::path::{Path, PathBuf};

use super::iso::Iso;
use super::sfo::Sfo;
use super::undo::Journal;
use crate::adapters::Gamelist;
use crate::import::numbered::numbered;

/// The command ES-DE starts a game installed into RPCS3 with: by the serial its file holds.
pub(super) const BY_SERIAL: &str = "RPCS3 Game Serial (Standalone)";
/// The command ES-DE starts a disc folder (`<Title>.ps3/`) with.
pub(super) const BY_FOLDER: &str = "RPCS3 Directory (Standalone)";
/// The command ES-DE starts a disc image with.
pub(super) const BY_IMAGE: &str = "RPCS3 ISO (Standalone)";

/// ES-DE's `ps3` folder and its game list.
pub(super) struct Library {
    pub roms: PathBuf,
    pub gamelist: PathBuf,
    /// The labels of the system's commands.
    pub commands: Vec<String>,
}

/// An entry of the folder and the title id it is for.
#[derive(Debug)]
pub(super) struct Entry {
    pub name: String,
    pub title_id: String,
    /// The folder a `.ps3` link leads to, when the entry is one.
    pub leads_to: Option<PathBuf>,
}

impl Library {
    /// Every entry whose title id can be told. An entry whose id cannot be read (a folder with no
    /// `PARAM.SFO`, an image that is no ISO) is no entry of a game the importer could duplicate;
    /// one that is there but cannot be opened is refused, as it may be that game's.
    pub(super) fn entries(&self) -> Result<Vec<Entry>, String> {
        let unreadable =
            |err: std::io::Error| format!("{} cannot be read: {err}", self.roms.display());
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.roms).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let link = fs::read_link(&path).ok().map(|to| match to.is_absolute() {
                true => to,
                false => self.roms.join(to),
            });
            let title_id = if lower.ends_with(".ps3") {
                if path.is_dir() {
                    for inside in FOLDER_SFOS {
                        readable(&path.join(inside))?;
                    }
                    folder_title_id(&path)
                } else {
                    readable(&path)?;
                    fs::read_to_string(&path)
                        .ok()
                        .map(|text| text.trim().to_owned())
                        .filter(|id| is_title_id(id))
                }
            } else if lower.ends_with(".iso") {
                readable(&path)?;
                image_title_id(&path)
            } else {
                None
            };
            if let Some(title_id) = title_id {
                found.push(Entry {
                    name,
                    title_id,
                    leads_to: link,
                });
            }
        }
        Ok(found)
    }

    /// The entry for the title id `id`, when there is one.
    pub(super) fn entry_for(&self, id: &str) -> Result<Option<Entry>, String> {
        Ok(self
            .entries()?
            .into_iter()
            .find(|entry| entry.title_id == id))
    }

    /// The entry for a game installed at `game` (`dev_hdd0/game/<ID>`): a serial file holding its
    /// id, or a `.ps3` link that leads to that folder.
    pub(super) fn entry_for_installed(
        &self,
        id: &str,
        game: &Path,
    ) -> Result<Option<Entry>, String> {
        let same = |to: &Path| match (fs::canonicalize(to), fs::canonicalize(game)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        Ok(self
            .entries()?
            .into_iter()
            .find(|entry| match &entry.leads_to {
                Some(to) => same(to),
                None => entry.title_id == id,
            }))
    }

    /// The first of `<title>.<extension>`, `<title> (2).<extension>`... that is free for every one
    /// of `extensions`, as its stem.
    pub(super) fn free_stem(&self, title: &str, extensions: &[&str]) -> String {
        (1..)
            .map(|attempt| numbered(&format!("{title}.x"), attempt))
            .map(|name| name.trim_end_matches(".x").to_owned())
            .find(|stem| {
                extensions.iter().all(|extension| {
                    self.roms
                        .join(format!("{stem}.{extension}"))
                        .symlink_metadata()
                        .is_err()
                })
            })
            .unwrap_or_else(|| title.to_owned())
    }

    /// Writes the serial file `<stem>.ps3` holding `id`.
    pub(super) fn write_serial(
        &self,
        stem: &str,
        id: &str,
        journal: &mut Journal,
    ) -> Result<String, String> {
        let name = format!("{stem}.ps3");
        let path = self.roms.join(&name);
        fs::write(&path, id)
            .map_err(|err| format!("{} cannot be written: {err}", path.display()))?;
        journal.made(path);
        Ok(name)
    }

    /// Adds `file`, called `title`, to the game list, started with `emulator`.
    pub(super) fn add_entry(
        &self,
        file: &str,
        title: &str,
        emulator: &str,
        journal: &mut Journal,
    ) -> Result<(), String> {
        if !self.commands.iter().any(|label| label == emulator) {
            return Err(format!(
                "ES-DE's ps3 system has no command \"{emulator}\" to start it with"
            ));
        }
        let path = &self.gamelist;
        let was = match fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(format!("{} cannot be read: {err}", path.display())),
        };
        let mut list = match &was {
            Some(bytes) => Gamelist::parse(&String::from_utf8_lossy(bytes))
                .map_err(|err| format!("{} cannot be read: {err}", path.display()))?,
            None => Gamelist::empty(),
        };
        list.add(&format!("./{file}"), title, emulator)
            .map_err(|err| format!("{} cannot be edited: {err}", path.display()))?;
        let folder = path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder)
            .map_err(|err| format!("{} cannot be made: {err}", folder.display()))?;
        let partial = folder.join(".gamelist.xml.emukeep-partial");
        fs::write(&partial, list.text())
            .and_then(|()| fs::rename(&partial, path))
            .map_err(|err| {
                let _ = fs::remove_file(&partial);
                format!("{} cannot be written: {err}", path.display())
            })?;
        journal.rewrote(path.clone(), was);
        Ok(())
    }
}

/// Whether `text` is a title id: nine letters and digits (`NPUB30133`, `BLUS30001`, `NP0APOLLO`).
pub(super) fn is_title_id(text: &str) -> bool {
    text.len() == 9
        && text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Where a game folder keeps its `PARAM.SFO`: a disc folder, then a game laid out as on the drive.
const FOLDER_SFOS: [&str; 2] = ["PS3_GAME/PARAM.SFO", "PARAM.SFO"];

/// Refuses an entry file that is there but cannot be opened: taking it for no entry would import
/// the game a second time beside it. A missing one (a link to nothing, a folder with no
/// `PARAM.SFO`) is simply no entry.
fn readable(path: &Path) -> Result<(), String> {
    match fs::File::open(path) {
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{} cannot be read: {err}", path.display())),
    }
}

/// The title id of a game folder: a disc folder's `PS3_GAME/PARAM.SFO`, or the `PARAM.SFO` of a
/// game laid out as on the drive.
pub(super) fn folder_title_id(folder: &Path) -> Option<String> {
    FOLDER_SFOS
        .iter()
        .find_map(|inside| Sfo::read(&folder.join(inside)).ok())
        .and_then(|sfo| sfo.title_id().map(str::to_owned))
}

/// The title id of a disc image, from the `PARAM.SFO` inside it, when that can be read.
pub(super) fn image_title_id(image: &Path) -> Option<String> {
    let bytes = Iso::open(image)
        .ok()?
        .read("PS3_GAME/PARAM.SFO", 64 * 1024)
        .ok()??;
    Sfo::parse(&bytes).ok()?.title_id().map(str::to_owned)
}
