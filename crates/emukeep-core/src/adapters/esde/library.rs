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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Active {
    pub label: String,
    pub emulator: Option<Emulator>,
}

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
    pub fn folder_of(&self, system: &EsSystem) -> PathBuf {
        let path = system
            .path
            .replace("%ROMPATH%", &self.roms.to_string_lossy());
        match path.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None => PathBuf::from(path),
        }
    }

    pub fn media_of(&self, system: &EsSystem) -> PathBuf {
        self.media.join(&system.name)
    }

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
