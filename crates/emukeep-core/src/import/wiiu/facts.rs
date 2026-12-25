//! What the importer and `doctor` ask the adapters about the machine before anything is placed:
//! ES-DE's `wiiu` system (its folder and the extensions it lists) and Cemu's MLC and game path.

use std::path::PathBuf;

use crate::adapters::{AdapterError, CUSTOM_SYSTEMS_FILE, CemuAdapter, EsDeAdapter};
use crate::import::library::{RomFacts, rom_facts};

/// The system ES-DE keeps Wii U games under, and the watch folder system they import from.
pub const SYSTEM: &str = "wiiu";

/// The extension of the `.wiiu` entries a base game gets, which only a custom ES-DE system lists.
pub const ENTRY_EXTENSION: &str = ".wiiu";

/// The command a `.wiiu` entry is started with, which the game list names for each entry, so the
/// system's own default (an image, by `%ROM%`) is left as it is. It is the label of the example
/// system in `docs/examples/es-de`.
pub const BY_TITLE_ID: &str = "Cemu title id (emukeep)";

/// Cemu's side of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemuFacts {
    /// The MLC, which `settings.xml` names or Cemu defaults.
    pub mlc: PathBuf,
    /// The first game path, where a NUS dump goes, or why there is none.
    pub game_path: Result<PathBuf, String>,
    /// Every game path, in `settings.xml`'s order: Cemu reads titles from each.
    pub game_paths: Vec<PathBuf>,
}

/// What the machine says about where Wii U files go. Each part is the reason it is missing when
/// it is: a part that is missing fails only the items that need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// ES-DE's `wiiu` system: its folder, game list, commands and extensions.
    pub rom: RomFacts,
    pub cemu: Result<CemuFacts, String>,
}

/// Asks these adapters, `None` meaning the machine has no way to tell.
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
    /// Why a base game cannot be given its `.wiiu` entry, when it cannot: ES-DE has no `wiiu`
    /// system, or the system does not list `.wiiu` or has no command to start one by its title id.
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
