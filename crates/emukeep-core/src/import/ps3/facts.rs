//! What the importer and `doctor` ask the adapters about the machine before anything is placed:
//! ES-DE's `ps3` folder and game list, and RPCS3's install, `dev_hdd0`, version and what it boots.

use std::path::PathBuf;
use std::time::Duration;

use crate::adapters::version::{self, Ability, Version};
use crate::adapters::{AdapterError, EsDeAdapter, Rpcs3, Rpcs3Install};
use crate::import::tool;

/// The system ES-DE keeps PS3 games under, and the watch folder system they import from.
pub const SYSTEM: &str = "ps3";

/// How long `rpcs3 --version` may take: it answers in well under a second (0.3 s to 0.7 s on the
/// author's machine), so this only stops one that hangs.
const VERSION_WAIT: Duration = Duration::from_secs(20);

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
    let (roms, gamelist) = match library {
        Ok(library) => match library.systems.iter().find(|system| system.name == SYSTEM) {
            Some(system) => (
                Ok(library.folder_of(system)),
                Ok(library.gamelist_of(system)),
            ),
            None => {
                let why = "ES-DE has no `ps3` system".to_owned();
                (Err(why.clone()), Err(why))
            }
        },
        Err(AdapterError::NoInstall { .. }) => {
            let why = "ES-DE was not found: it has no folder in the home".to_owned();
            (Err(why.clone()), Err(why))
        }
        Err(err) => {
            let why = format!("ES-DE's settings cannot be read: {err}");
            (Err(why.clone()), Err(why))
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
        rpcs3,
    }
}

/// The installed build: what `rpcs3 --version` prints, run with RPCS3's own folders moved aside,
/// else the build its log was last written by. `--version` opens RPCS3's window code and fails
/// with no display (the watch unit, a remote shell); the log names the build that ran last, and
/// every package install rewrites it.
pub fn read_version(install: &Rpcs3Install) -> Result<Version, String> {
    let printed = run_version(install);
    if let Ok(version) = &printed {
        return Ok(version.clone());
    }
    let header = std::fs::File::open(install.log()).and_then(|file| {
        let mut first = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(file), &mut first)?;
        Ok(first)
    });
    match header.ok().as_deref().and_then(Rpcs3::version_in) {
        Some(version) => Ok(version),
        None => printed.map_err(|why| format!("{why}, and its log names no build")),
    }
}

/// Runs `rpcs3 --version`, with RPCS3's own folders moved aside, and reads the build it prints.
fn run_version(install: &Rpcs3Install) -> Result<Version, String> {
    let scratch = tempfile::tempdir()
        .map_err(|err| format!("RPCS3's version cannot be read: no scratch folder: {err}"))?;
    let printed = tool::output(
        install.version_command(scratch.path()),
        "RPCS3",
        VERSION_WAIT,
        &|| false,
    )
    .map_err(|ran| match ran {
        tool::Ran::Failed(why) => format!("RPCS3's version cannot be read: {why}"),
        tool::Ran::Interrupted | tool::Ran::Done => "RPCS3's version cannot be read".to_owned(),
    })?;
    Rpcs3::version_in(&printed).ok_or_else(|| {
        let line = printed
            .lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty())
            .unwrap_or("nothing");
        format!("RPCS3's version cannot be read: `rpcs3 --version` printed {line:?}")
    })
}
