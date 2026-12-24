//! ES-DE's library as it is on this machine: the ROM and media folders its settings name, its
//! systems, and where each system's games, media and list are.
//!
//! ES-DE keeps `ROMDirectory` and `MediaDirectory` in `settings/es_settings.xml`. When one is not
//! set, EmuDeck's folder holds them (`roms` and `tools/downloaded_media` under its
//! `emulationPath`), and without EmuDeck ES-DE's own defaults do (`~/ROMs`,
//! `~/ES-DE/downloaded_media`). A system's list is `gamelists/<system>/gamelist.xml` of ES-DE's
//! folder, or in the system's own folder when `LegacyGamelistFileLocation` is on.

use std::path::{Path, PathBuf};

use super::emulator::Emulator;
use super::gamelist::Gamelist;
use super::systems::{self, EsSystem};
use super::{CUSTOM_SYSTEMS, EsDeAdapter, FOLDER};
use crate::adapters::adapter::{AdapterError, read_file};
use crate::adapters::codec::{Codec, XmlDocument};
use crate::intent::{NativeKey, Value};

const SETTINGS: &str = "settings/es_settings.xml";
const MEDIA_FOLDER: &str = "downloaded_media";

/// The emulator ES-DE starts a game of a system with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Active {
    /// The label of the command: what `<alternativeEmulator>` names, or the default's.
    pub label: String,
    /// What the command starts, `None` when the list names a label the system has no command for.
    pub emulator: Option<Emulator>,
}

/// ES-DE's ROM and media folders and systems.
#[derive(Debug, Clone)]
pub struct EsDeLibrary {
    pub roms: PathBuf,
    pub media: PathBuf,
    pub systems: Vec<EsSystem>,
    home: PathBuf,
    es_de: PathBuf,
    legacy_gamelists: bool,
}

impl EsDeAdapter {
    /// Reads ES-DE's settings and systems. No ES-DE folder is [`AdapterError::NoInstall`].
    pub fn library(&self) -> Result<EsDeLibrary, AdapterError> {
        let es_de = self.host.home.join(FOLDER);
        if !es_de.is_dir() {
            return Err(AdapterError::NoInstall {
                target: self.name.clone(),
            });
        }
        let settings = match read_file(&self.name, "es_settings.xml", &es_de.join(SETTINGS)) {
            Ok(text) => Some(XmlDocument::open("es_settings.xml", &text)?),
            Err(AdapterError::NotFound { .. }) => None,
            Err(err) => return Err(err),
        };
        let setting = |name: &str| -> Result<Option<Value>, AdapterError> {
            let Some(doc) = &settings else {
                return Ok(None);
            };
            Ok(doc.get(&NativeKey::new("es_settings.xml", None, name))?)
        };
        let folder = |name: &str| -> Result<Option<PathBuf>, AdapterError> {
            Ok(match setting(name)? {
                Some(Value::String(path)) if !path.is_empty() => {
                    Some(expand(&path, &self.host.home))
                }
                _ => None,
            })
        };
        let emudeck =
            super::super::EmuDeckAdapter::new("emudeck", self.host.clone()).emulation_path()?;
        let roms = folder("ROMDirectory")?.unwrap_or_else(|| match &emudeck {
            Some(path) => path.join("roms"),
            None => self.host.home.join("ROMs"),
        });
        let media = folder("MediaDirectory")?.unwrap_or_else(|| match &emudeck {
            Some(path) => path.join("tools").join(MEDIA_FOLDER),
            None => es_de.join(MEDIA_FOLDER),
        });
        let custom = es_de.join(CUSTOM_SYSTEMS).join("es_systems.xml");
        let custom_text = match read_file(&self.name, "es_systems.xml", &custom) {
            Ok(text) => Some(text),
            Err(AdapterError::NotFound { .. }) => None,
            Err(err) => return Err(err),
        };
        Ok(EsDeLibrary {
            roms,
            media,
            systems: systems::systems(custom_text.as_deref().map(|text| (custom.as_path(), text)))?,
            home: self.host.home.clone(),
            es_de,
            legacy_gamelists: matches!(
                setting("LegacyGamelistFileLocation")?,
                Some(Value::Boolean(true))
            ),
        })
    }
}

impl EsDeLibrary {
    /// The folder the system's games are in, whether or not it is there.
    pub fn folder_of(&self, system: &EsSystem) -> PathBuf {
        let path = system
            .path
            .replace("%ROMPATH%", &self.roms.to_string_lossy());
        match path.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None => PathBuf::from(path),
        }
    }

    /// The folder of the system's media: one folder per media type under it.
    pub fn media_of(&self, system: &EsSystem) -> PathBuf {
        self.media.join(&system.name)
    }

    /// Where the system's `gamelist.xml` is, whether or not it is there.
    pub fn gamelist_of(&self, system: &EsSystem) -> PathBuf {
        if self.legacy_gamelists {
            self.folder_of(system).join("gamelist.xml")
        } else {
            self.es_de
                .join("gamelists")
                .join(&system.name)
                .join("gamelist.xml")
        }
    }

    /// The emulator ES-DE starts the games of `system` with: the command its list's
    /// `<alternativeEmulator>` names, else the system's first. `gamelist` is the text of the
    /// system's list, when it has one.
    pub fn active_of(
        &self,
        system: &EsSystem,
        gamelist: Option<&str>,
    ) -> Result<Option<Active>, AdapterError> {
        let label = match gamelist {
            Some(text) => Gamelist::parse(text)?.system_emulator()?,
            None => None,
        };
        Ok(self.active(system, label.as_deref()))
    }

    /// The emulator ES-DE starts the game whose file is `file` with: the command its own
    /// `<altemulator>` names, when the list gives it one, else what [`Self::active_of`] says.
    pub fn active_for(
        &self,
        system: &EsSystem,
        gamelist: Option<&str>,
        file: &str,
    ) -> Result<Option<Active>, AdapterError> {
        let Some(text) = gamelist else {
            return Ok(self.active(system, None));
        };
        let list = Gamelist::parse(text)?;
        let own = list
            .games()?
            .into_iter()
            .find(|game| game.file() == Some(file))
            .and_then(|game| game.emulator);
        let label = match own {
            Some(label) => Some(label),
            None => list.system_emulator()?,
        };
        Ok(self.active(system, label.as_deref()))
    }

    /// The command `label` names, else the system's first.
    fn active(&self, system: &EsSystem, label: Option<&str>) -> Option<Active> {
        let command = match label {
            Some(label) => (
                label.to_owned(),
                system.commands.iter().find(|c| c.label == label),
            ),
            None => {
                let first = system.commands.first()?;
                (first.label.clone(), Some(first))
            }
        };
        Some(Active {
            label: command.0,
            emulator: command.1.map(|c| Emulator::of(&c.command)),
        })
    }
}

fn expand(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    }
}
