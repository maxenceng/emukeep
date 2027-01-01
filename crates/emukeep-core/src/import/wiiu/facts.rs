use std::path::PathBuf;

use crate::adapters::{AdapterError, CUSTOM_SYSTEMS_FILE, CemuAdapter, EsDeAdapter};
use crate::import::library::{RomFacts, rom_facts};

pub const SYSTEM: &str = "wiiu";

pub const ENTRY_EXTENSION: &str = ".wiiu";

pub const BY_TITLE_ID: &str = "Cemu title id (emukeep)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemuFacts {
    pub mlc: PathBuf,
    pub game_path: Result<PathBuf, String>,
    pub game_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub rom: RomFacts,
    pub cemu: Result<CemuFacts, String>,
}

pub fn facts_of(esde: Option<&EsDeAdapter>, cemu: Option<&CemuAdapter>) -> Facts {
    let storage = cemu.map(CemuAdapter::wiiu_storage);
    let cemu = match storage {
        Some(Ok(storage)) => Ok(CemuFacts {
            mlc: storage.mlc,
            game_path: storage.game_paths.first().cloned().ok_or_else(|| {
                format!(
                    "{} lists no game path: add one in Cemu (Options, General settings, Game paths)",
                    storage.settings.display()
                )
            }),
            game_paths: storage.game_paths,
        }),
        Some(Err(AdapterError::NoInstall { .. })) | None => Err(
            "Cemu was not found: no Cemu*.AppImage in ~/Applications, no info.cemu.Cemu Flatpak and no Cemu on PATH"
                .to_owned(),
        ),
        Some(Err(err)) => Err(format!("Cemu's settings cannot be read: {err}")),
    };
    Facts {
        rom: rom_facts(esde, SYSTEM),
        cemu,
    }
}

impl Facts {
    pub fn missing_entry_support(&self) -> Option<String> {
        if let Err(why) = &self.rom.roms {
            return Some(why.clone());
        }
        if !self.rom.extensions.iter().any(|e| e == ENTRY_EXTENSION) {
            return Some(format!(
                "ES-DE's wiiu system does not list {ENTRY_EXTENSION}: place a custom wiiu system that does with a file in {CUSTOM_SYSTEMS_FILE}"
            ));
        }
        if !self.rom.commands.iter().any(|label| label == BY_TITLE_ID) {
            return Some(format!(
                "ES-DE's wiiu system has no \"{BY_TITLE_ID}\" command to start a {ENTRY_EXTENSION} entry with: add it with a system in {CUSTOM_SYSTEMS_FILE}"
            ));
        }
        None
    }
}
