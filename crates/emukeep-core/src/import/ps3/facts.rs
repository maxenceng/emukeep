//! What the importer and `doctor` ask the adapters about the machine before anything is placed:
//! ES-DE's `ps3` folder and game list, and RPCS3's install, `dev_hdd0`, version and what it boots.

use std::path::PathBuf;

use crate::adapters::version::{self, Ability, TableError, Version};
use crate::adapters::{AdapterError, EsDeAdapter, Rpcs3, Rpcs3Install, RunOutput};
use crate::import::library::{RomFacts, rom_facts};
use crate::import::tool;

/// The system ES-DE keeps PS3 games under, and the watch folder system they import from.
pub const SYSTEM: &str = "ps3";

/// RPCS3's side of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rpcs3Facts {
    pub install: Rpcs3Install,
    /// The folder `vfs.yml` maps `/dev_hdd0/` to, or why it cannot be told.
    pub dev_hdd0: Result<PathBuf, String>,
    /// The installed build, or why it cannot be read.
    pub version: Result<Version, String>,
}

impl Rpcs3Facts {
    /// Whether the installed build does `ability`: one whose version cannot be read does not.
    pub fn has(&self, ability: Ability) -> Result<bool, TableError> {
        Ok(version::rpcs3()?.has(ability, self.version.as_ref().ok()))
    }

    /// The installed build as RPCS3 names it, when it can be read.
    pub fn version_text(&self) -> Option<String> {
        self.version
            .as_ref()
            .ok()
            .map(|version| version::RPCS3.scheme.format(version))
    }

    /// Why the installed build does not do `ability`, as a sentence; `None` when it does.
    pub fn lacks(&self, ability: Ability) -> Result<Option<String>, TableError> {
        if self.has(ability)? {
            return Ok(None);
        }
        let from = version::rpcs3()?
            .has_from(ability)
            .map(|from| version::RPCS3.scheme.format(from))
            .map_or_else(String::new, |from| format!(" (from {from} on)"));
        let what = match ability {
            Ability::BootsIso => "boot disc images",
            Ability::BootsEncryptedIso => "boot encrypted disc images",
        };
        Ok(Some(match &self.version {
            Ok(_) => format!(
                "RPCS3 {} does not {what}{from}",
                self.version_text().unwrap_or_default()
            ),
            Err(why) => format!("{why}, so it is taken not to {what}"),
        }))
    }
}

/// What the machine says about where PS3 games go. Each part is the reason it is missing when it
/// is: a part that is missing fails only what needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// ES-DE's `ps3` system: its folder, game list and commands.
    pub rom: RomFacts,
    pub rpcs3: Result<Rpcs3Facts, String>,
}

/// Asks these adapters, `None` meaning the machine has no way to tell. `version_of` reads an
/// install's version: [`read_version`] runs it, a test hands in its own.
pub fn facts_of(
    esde: Option<&EsDeAdapter>,
    rpcs3: Option<&Rpcs3>,
    version_of: &dyn Fn(&Rpcs3Install) -> Result<Version, String>,
) -> Facts {
    let rpcs3 = match rpcs3.map(Rpcs3::install) {
        Some(Ok(install)) => Ok(Rpcs3Facts {
            dev_hdd0: install.dev_hdd0().map_err(|err| {
                format!(
                    "RPCS3's {} cannot be read: {err}",
                    install.config.join("vfs.yml").display()
                )
            }),
            version: version_of(&install),
            install,
        }),
        Some(Err(AdapterError::NoInstall { .. })) | None => Err(
            "RPCS3 was not found: no rpcs3*.AppImage in ~/Applications and no net.rpcs3.RPCS3 Flatpak"
                .to_owned(),
        ),
        Some(Err(err)) => Err(format!("RPCS3 cannot be read: {err}")),
    };
    Facts {
        rom: rom_facts(esde, SYSTEM),
        rpcs3,
    }
}

/// The installed build, as [`Rpcs3Install::version`] reads it, running `rpcs3 --version` as every
/// outside program is run: in its own process group, stopped with it after the time limit.
pub fn read_version(install: &Rpcs3Install) -> Result<Version, String> {
    install.version(
        &|command, wait| match tool::output(command, "RPCS3", wait, &|| false) {
            Ok(printed) => Ok(RunOutput {
                out: printed.out,
                complaint: printed.complaint,
            }),
            Err(tool::Ran::Failed(why)) => Err(why),
            Err(tool::Ran::Interrupted | tool::Ran::Done) => Err("it was stopped".to_owned()),
        },
    )
}
