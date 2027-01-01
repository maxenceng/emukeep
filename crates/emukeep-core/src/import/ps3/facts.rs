use std::path::PathBuf;

use crate::adapters::version::{self, Ability, TableError, Version};
use crate::adapters::{AdapterError, EsDeAdapter, Rpcs3, Rpcs3Install, RunOutput};
use crate::import::library::{RomFacts, rom_facts};
use crate::import::tool;

pub const SYSTEM: &str = "ps3";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rpcs3Facts {
    pub install: Rpcs3Install,
    pub dev_hdd0: Result<PathBuf, String>,
    pub version: Result<Version, String>,
}

impl Rpcs3Facts {
    pub fn has(&self, ability: Ability) -> Result<bool, TableError> {
        Ok(version::rpcs3()?.has(ability, self.version.as_ref().ok()))
    }

    pub fn version_text(&self) -> Option<String> {
        self.version
            .as_ref()
            .ok()
            .map(|version| version::RPCS3.scheme.format(version))
    }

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub rom: RomFacts,
    pub rpcs3: Result<Rpcs3Facts, String>,
}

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
