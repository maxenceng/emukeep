//! What the importer and `doctor` ask the adapters about the machine before anything is placed:
//! ES-DE's `ps3` folder and game list, and RPCS3's install, `dev_hdd0`, version and what it boots.

use std::path::PathBuf;

use crate::adapters::version::{self, Ability, Version};
use crate::adapters::{AdapterError, EsDeAdapter, Rpcs3, Rpcs3Install, RunOutput};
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
    pub fn has(&self, ability: Ability) -> bool {
        version::rpcs3().has(ability, self.version.as_ref().ok())
    }

    /// The installed build as RPCS3 names it, when it can be read.
    pub fn version_text(&self) -> Option<String> {
        self.version
            .as_ref()
            .ok()
            .map(|version| version::rpcs3().scheme().format(version))
    }

    /// Why the installed build does not do `ability`, as a sentence; `None` when it does.
    pub fn lacks(&self, ability: Ability) -> Option<String> {
        if self.has(ability) {
            return None;
        }
        let from = version::rpcs3()
            .has_from(ability)
            .map(|from| version::rpcs3().scheme().format(from))
            .map_or_else(String::new, |from| format!(" (from {from} on)"));
        let what = match ability {
            Ability::BootsIso => "boot disc images",
            Ability::BootsEncryptedIso => "boot encrypted disc images",
        };
        Some(match &self.version {
            Ok(_) => format!(
                "RPCS3 {} does not {what}{from}",
                self.version_text().unwrap_or_default()
            ),
            Err(why) => format!("{why}, so it is taken not to {what}"),
        })
    }
}

/// What the machine says about where PS3 games go. Each part is the reason it is missing when it
/// is: a part that is missing fails only what needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// ES-DE's folder of the `ps3` system, where disc games and serial files go.
    pub roms: Result<PathBuf, String>,
    /// Where the `ps3` system's `gamelist.xml` is, whether or not it is there.
    pub gamelist: Result<PathBuf, String>,
    /// The labels of the `ps3` system's commands: an entry names one as its `<altemulator>`,
    /// which ES-DE can start only when the system has it (a `custom_systems/` one may not).
    pub commands: Vec<String>,
    pub rpcs3: Result<Rpcs3Facts, String>,
}

/// Asks these adapters, `None` meaning the machine has no way to tell. `version_of` reads an
/// install's version: [`read_version`] runs it, a test hands in its own.
pub fn facts_of(
    esde: Option<&EsDeAdapter>,
    rpcs3: Option<&Rpcs3>,
    version_of: &dyn Fn(&Rpcs3Install) -> Result<Version, String>,
) -> Facts {
    let library = esde.map_or_else(
        || {
            Err(AdapterError::NoInstall {
                target: "esde".to_owned(),
            })
        },
        EsDeAdapter::library,
    );
    let (roms, gamelist, commands) = match library {
        Ok(library) => match library.systems.iter().find(|system| system.name == SYSTEM) {
            Some(system) => (
                Ok(library.folder_of(system)),
                Ok(library.gamelist_of(system)),
                system.commands.iter().map(|c| c.label.clone()).collect(),
            ),
            None => {
                let why = "ES-DE has no `ps3` system".to_owned();
                (Err(why.clone()), Err(why), Vec::new())
            }
        },
        Err(AdapterError::NoInstall { .. }) => {
            let why = "ES-DE was not found: it has no folder in the home".to_owned();
            (Err(why.clone()), Err(why), Vec::new())
        }
        Err(err) => {
            let why = format!("ES-DE's settings cannot be read: {err}");
            (Err(why.clone()), Err(why), Vec::new())
        }
    };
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
        roms,
        gamelist,
        commands,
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
