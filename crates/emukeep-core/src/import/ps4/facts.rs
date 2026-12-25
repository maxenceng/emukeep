//! What the importer and `doctor` ask the adapters about the machine before anything is placed:
//! ES-DE's `ps4` system and shadPS4's install, install dirs and addon dir.

use std::path::PathBuf;

use crate::adapters::{AdapterError, EsDeAdapter, Shadps4, Shadps4Install};
use crate::import::library::{RomFacts, rom_facts};

/// The system ES-DE keeps PS4 games under, and the watch folder system they import from.
pub const SYSTEM: &str = "ps4";

/// The command ES-DE starts a game with: by the serial its file holds.
pub const BY_SERIAL: &str = "shadPS4 Game Serial (Standalone)";

/// Where ES-DE reads the systems a user adds or changes, as the user's home spells it.
pub const CUSTOM_SYSTEMS_FILE: &str = "~/ES-DE/custom_systems/es_systems.xml";

/// shadPS4's side of it. Each part is the reason it is missing when it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadps4Facts {
    pub install: Shadps4Install,
    /// The install dirs the settings enable, in their order, or why there are none.
    pub install_dirs: Result<Vec<PathBuf>, String>,
    /// The addon dir, or why there is none.
    pub addon_dir: Result<PathBuf, String>,
}

/// What the machine says about where PS4 games go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// ES-DE's `ps4` system: its folder, game list and commands.
    pub rom: RomFacts,
    pub shadps4: Result<Shadps4Facts, String>,
}

/// Asks these adapters, `None` meaning the machine has no way to tell.
pub fn facts_of(esde: Option<&EsDeAdapter>, shadps4: Option<&Shadps4>) -> Facts {
    let shadps4 = match shadps4.map(Shadps4::install) {
        Some(Ok(install)) => Ok(from_config(install)),
        Some(Err(AdapterError::NoInstall { .. })) | None => Err(
            "shadPS4 was not found: no shadps4*.AppImage in ~/Applications and no net.shadps4.shadPS4 Flatpak"
                .to_owned(),
        ),
        Some(Err(err)) => Err(format!("shadPS4 cannot be read: {err}")),
    };
    Facts {
        rom: rom_facts(esde, SYSTEM),
        shadps4,
    }
}

fn from_config(install: Shadps4Install) -> Shadps4Facts {
    match install.config() {
        Ok(config) => {
            let dirs = config.enabled_install_dirs();
            let named_nothing = |what: &str| {
                format!(
                    "{} names no {what}: add one in shadPS4's settings",
                    config.file.display()
                )
            };
            Shadps4Facts {
                install_dirs: if dirs.is_empty() {
                    Err(named_nothing("enabled install dir"))
                } else {
                    Ok(dirs)
                },
                addon_dir: config
                    .addon_dir
                    .clone()
                    .ok_or_else(|| named_nothing("addon dir")),
                install,
            }
        }
        Err(err) => {
            let why = format!("shadPS4's settings cannot be read: {err}");
            Shadps4Facts {
                install_dirs: Err(why.clone()),
                addon_dir: Err(why),
                install,
            }
        }
    }
}

impl Facts {
    /// Why no PS4 item can be imported right now, when something about the machine says so: a
    /// reason that is no item's fault, which leaves every item in the watch folder.
    pub fn problem(&self) -> Option<String> {
        if let Some(why) = self.missing_command() {
            return Some(why);
        }
        if let Ok(roms) = &self.rom.roms
            && !roms.is_dir()
        {
            return Some(format!(
                "ES-DE's ps4 folder {} was not found",
                roms.display()
            ));
        }
        let shadps4 = match &self.shadps4 {
            Ok(shadps4) => shadps4,
            Err(why) => return Some(why.clone()),
        };
        shadps4
            .install_dirs
            .as_ref()
            .err()
            .or(shadps4.addon_dir.as_ref().err())
            .cloned()
    }

    /// Why ES-DE cannot start a PS4 game by its serial, when it cannot: it has no `ps4` system,
    /// or the system has no such command.
    pub fn missing_command(&self) -> Option<String> {
        if let Err(why) = &self.rom.roms {
            return Some(why.clone());
        }
        if self.rom.commands.iter().any(|label| label == BY_SERIAL) {
            return None;
        }
        Some(format!(
            "ES-DE's ps4 system has no \"{BY_SERIAL}\" command: add it with a system in {CUSTOM_SYSTEMS_FILE}"
        ))
    }
}
