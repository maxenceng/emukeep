//! ES-DE's folder of one system as an importer writes into it: what ES-DE says of the system (its
//! ROM folder, game list and the labels of its commands), and the entries an importer adds: a
//! **serial file** (`<Title>.<system>` holding a serial, for a game an emulator already has) and a
//! game list entry with its own `<altemulator>`, so the system's `<alternativeEmulator>` is never
//! touched.

use std::fs;
use std::path::{Path, PathBuf};

use super::numbered::numbered;
use super::undo::Journal;
use crate::adapters::{AdapterError, EsDeAdapter, Gamelist};

/// What ES-DE says of one system. Each part is the reason it is missing when it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomFacts {
    /// ES-DE's folder of the system.
    pub roms: Result<PathBuf, String>,
    /// Where the system's `gamelist.xml` is, whether or not it is there.
    pub gamelist: Result<PathBuf, String>,
    /// The labels of the system's commands: an entry names one as its `<altemulator>`, which
    /// ES-DE can start only when the system has it (a `custom_systems/` one may not).
    pub commands: Vec<String>,
    /// The extensions the system lists, lowercase with their dots; none when it has no system.
    pub extensions: Vec<String>,
}

/// Asks `esde`, `None` meaning the machine has no way to tell, about `system`.
pub fn rom_facts(esde: Option<&EsDeAdapter>, system: &str) -> RomFacts {
    let library = esde.map_or_else(
        || {
            Err(AdapterError::NoInstall {
                target: "esde".to_owned(),
            })
        },
        EsDeAdapter::library,
    );
    let (roms, gamelist, commands, extensions) = match library {
        Ok(library) => match library.systems.iter().find(|known| known.name == system) {
            Some(known) => (
                Ok(library.folder_of(known)),
                Ok(library.gamelist_of(known)),
                known.commands.iter().map(|c| c.label.clone()).collect(),
                known.extensions.clone(),
            ),
            None => {
                let why = format!("ES-DE has no `{system}` system");
                (Err(why.clone()), Err(why), Vec::new(), Vec::new())
            }
        },
        Err(AdapterError::NoInstall { .. }) => {
            let why = "ES-DE was not found: it has no folder in the home".to_owned();
            (Err(why.clone()), Err(why), Vec::new(), Vec::new())
        }
        Err(err) => {
            let why = format!("ES-DE's settings cannot be read: {err}");
            (Err(why.clone()), Err(why), Vec::new(), Vec::new())
        }
    };
    RomFacts {
        roms,
        gamelist,
        commands,
        extensions,
    }
}

/// ES-DE's folder of `system` and its game list.
pub(in crate::import) struct Library {
    /// The system's name, which is also the extension of the files holding an id it writes
    /// (serial files for `ps3` and `ps4`, `.wiiu` entries for `wiiu`), the only systems that write them. A system whose two differ needs its own field.
    pub system: &'static str,
    pub roms: PathBuf,
    pub gamelist: PathBuf,
    /// The labels of the system's commands.
    pub commands: Vec<String>,
}

impl Library {
    /// The folder and list of `facts`, which must be there: `system`'s folder is a folder.
    pub(in crate::import) fn of(system: &'static str, facts: &RomFacts) -> Result<Self, String> {
        let roms = facts.roms.clone()?;
        if !roms.is_dir() {
            return Err(format!(
                "ES-DE's {system} folder {} was not found",
                roms.display()
            ));
        }
        Ok(Self {
            system,
            roms,
            gamelist: facts.gamelist.clone()?,
            commands: facts.commands.clone(),
        })
    }

    /// The first of `<title>.<extension>`, `<title> (2).<extension>`... that is free for every one
    /// of `extensions`, as its stem.
    pub(in crate::import) fn free_stem(&self, title: &str, extensions: &[&str]) -> String {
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

    /// Writes the file `<stem>.<system>` holding `id`: a serial file, or a `.wiiu` entry.
    pub(in crate::import) fn write_serial(
        &self,
        stem: &str,
        id: &str,
        journal: &mut Journal,
    ) -> Result<String, String> {
        let name = format!("{stem}.{}", self.system);
        let path = self.roms.join(&name);
        fs::write(&path, id)
            .map_err(|err| format!("{} cannot be written: {err}", path.display()))?;
        journal.made(path);
        Ok(name)
    }

    /// Adds `file`, called `title`, to the game list, started with `emulator`.
    pub(in crate::import) fn add_entry(
        &self,
        file: &str,
        title: &str,
        emulator: &str,
        journal: &mut Journal,
    ) -> Result<(), String> {
        if !self.commands.iter().any(|label| label == emulator) {
            return Err(format!(
                "ES-DE's {} system has no command \"{emulator}\" to start it with",
                self.system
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
            None => Gamelist::empty()
                .map_err(|err| format!("a new {} cannot be started: {err}", path.display()))?,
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
