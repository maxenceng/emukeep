//! RPCS3: the adapter `apply` writes its patches and settings with ([`Rpcs3Adapter`]), and what
//! `import` needs of it ([`Rpcs3`]): where an install is (the AppImage in `~/Applications`, or
//! the Flatpak `net.rpcs3.RPCS3`), its config and log folders, the `dev_hdd0` its `vfs.yml`
//! names, how to read its version and to install a package with it, and whether it runs.
//!
//! RPCS3 keeps its config in `$XDG_CONFIG_HOME/rpcs3` when that variable is absolute, else
//! `~/.config/rpcs3`, and its log in `$XDG_CACHE_HOME/rpcs3/RPCS3.log`, else
//! `~/.cache/rpcs3/RPCS3.log` (`fs::get_config_dir`, `fs::get_cache_dir`); the Flatpak has its own
//! under `~/.var/app`. Each start rewrites the log.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::adapter::{AdapterError, InstallKind, RunState, StartCommand, read_file};
use super::codec::{self, Format};
use super::flatpak::Deployment;
use super::host::Host;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::serial::Serial;
use super::version::{self, Version};
use super::{appimage, flatpak};
use crate::intent::{NativeKey, Value};

mod adapter;
mod content;
mod patch_config;
mod patch_file;

pub use adapter::Rpcs3Adapter;
pub(super) use adapter::{game_id_problem, game_key_problem};

/// RPCS3's app id: the Flatpak's.
pub const FLATPAK_ID: &str = "net.rpcs3.RPCS3";

/// The binary, which is what an AppImage holds and what the Flatpak runs.
const BINARY: &str = "rpcs3";

/// The file that maps RPCS3's virtual drives to folders.
const VFS: &str = "vfs.yml";

/// What `vfs.yml` maps `/dev_hdd0/` to when it does not say: RPCS3's own default.
const DEFAULT_HDD0: &str = "$(EmulatorDir)dev_hdd0/";

/// How long `rpcs3 --version` may take: it answers in well under a second (0.3 s to 0.7 s on the
/// author's machine), so this only stops one that hangs.
pub const VERSION_WAIT: Duration = Duration::from_secs(20);

/// What a program run to its end wrote: its output, and its last line of complaint when it wrote
/// any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub out: String,
    pub complaint: Option<String>,
}

/// RPCS3 on this machine.
#[derive(Debug, Clone)]
pub struct Rpcs3 {
    host: Host,
}

/// One install of RPCS3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rpcs3Install {
    pub kind: InstallKind,
    /// The AppImage, or `flatpak`.
    program: PathBuf,
    /// The Flatpak's app id; `None` for an AppImage.
    app_id: Option<String>,
    /// The folder RPCS3 keeps its config in: `vfs.yml`, `config.yml`, `games.yml`.
    pub config: PathBuf,
    /// The folder RPCS3 writes `RPCS3.log` into.
    cache: PathBuf,
    /// Where the Flatpak is deployed; `None` for an AppImage.
    deployment: Option<Deployment>,
}

impl Rpcs3 {
    pub fn new(host: Host) -> Self {
        Self { host }
    }

    /// Every install, AppImages first (in name order), then the Flatpak of each installation.
    pub fn installs(&self) -> Vec<Rpcs3Install> {
        let xdg = |variable: &str, fallback: &str| {
            self.host
                .absolute_env(variable)
                .unwrap_or_else(|| self.host.home.join(fallback))
                .join(BINARY)
        };
        let (config, cache) = (
            xdg("XDG_CONFIG_HOME", ".config"),
            xdg("XDG_CACHE_HOME", ".cache"),
        );
        let mut found: Vec<Rpcs3Install> =
            appimage::named(&self.host.home.join("Applications"), BINARY)
                .into_iter()
                .map(|image| Rpcs3Install {
                    kind: InstallKind::AppImage,
                    program: image,
                    app_id: None,
                    config: config.clone(),
                    cache: cache.clone(),
                    deployment: None,
                })
                .collect();
        let sandbox = self.host.home.join(".var/app").join(FLATPAK_ID);
        if let Some(active) = flatpak::active_deployments(&self.host, FLATPAK_ID)
            .into_iter()
            .next()
        {
            found.push(Rpcs3Install {
                kind: InstallKind::Flatpak,
                program: self
                    .host
                    .find_binary(&["flatpak"])
                    .unwrap_or_else(|| PathBuf::from("flatpak")),
                app_id: Some(FLATPAK_ID.to_owned()),
                config: sandbox.join("config").join(BINARY),
                cache: sandbox.join("cache").join(BINARY),
                deployment: Some(active.deployment),
            });
        }
        found
    }

    /// The install `import` uses: the first whose config folder holds a `vfs.yml` or a
    /// `config.yml`, as one that has been run does, else the first.
    pub fn install(&self) -> Result<Rpcs3Install, AdapterError> {
        let installs = self.installs();
        installs
            .iter()
            .find(|install| {
                install.config.join(VFS).is_file() || install.config.join("config.yml").is_file()
            })
            .or_else(|| installs.first())
            .cloned()
            .ok_or_else(|| AdapterError::NoInstall {
                target: BINARY.to_owned(),
            })
    }

    /// Whether RPCS3 runs: an AppImage goes by the executable inside it, the Flatpak by its app id.
    pub fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        [
            run_state(processes, Some(BINARY), None),
            run_state(processes, None, Some(FLATPAK_ID)),
            runs_executable(processes, BINARY),
        ]
        .into_iter()
        .fold(RunState::NotRunning, worse)
    }
}

impl Rpcs3Install {
    /// Where `vfs.yml` puts `/dev_hdd0/`, with `$(EmulatorDir)` replaced by the folder the file
    /// names for it, or the config folder when it names none, as RPCS3 does. A file or a key that
    /// is not there is RPCS3's default, `$(EmulatorDir)dev_hdd0/`.
    pub fn dev_hdd0(&self) -> Result<PathBuf, AdapterError> {
        let path = self.config.join(VFS);
        let text = match read_file(BINARY, VFS, &path) {
            Ok(text) => text,
            Err(AdapterError::NotFound { .. }) => String::new(),
            Err(err) => return Err(err),
        };
        let file = codec::open(Format::Yaml, VFS, &text)?;
        let entry = |key: &str| -> Result<Option<String>, AdapterError> {
            match file.get(&NativeKey::new(VFS, None, key))? {
                Some(Value::String(text)) => Ok(Some(text)),
                None => Ok(None),
                Some(_) => Err(AdapterError::Io {
                    path: path.clone(),
                    message: format!("{key} is not a folder"),
                }),
            }
        };
        let hdd0 = entry("/dev_hdd0/")?.unwrap_or_else(|| DEFAULT_HDD0.to_owned());
        if hdd0.is_empty() {
            return Err(AdapterError::Io {
                path,
                message: "it maps /dev_hdd0/ to no folder".to_owned(),
            });
        }
        let emulator_dir = entry("$(EmulatorDir)")?
            .filter(|dir| !dir.is_empty())
            .unwrap_or_else(|| format!("{}/", self.config.display()));
        Ok(PathBuf::from(hdd0.replace("$(EmulatorDir)", &emulator_dir)))
    }

    /// How the install is started: the AppImage itself, or `flatpak run`.
    pub fn start(&self) -> StartCommand {
        match &self.app_id {
            None => StartCommand::program(&self.program),
            Some(app_id) => StartCommand::flatpak(app_id, self.deployment.clone()),
        }
    }

    /// The install as `doctor` names it: the AppImage's path, or the Flatpak's id.
    pub fn describe(&self) -> String {
        match self.kind {
            InstallKind::Flatpak => format!("the Flatpak {FLATPAK_ID}"),
            _ => self.program.display().to_string(),
        }
    }

    /// RPCS3's log, which an install writes what went wrong into.
    pub fn log(&self) -> PathBuf {
        self.cache.join("RPCS3.log")
    }

    /// The installed build: what `rpcs3 --version` prints, run with RPCS3's own folders moved
    /// aside, else the build its log was last written by. `--version` opens RPCS3's window code
    /// and fails with no display (the watch unit, a remote shell); the log names the build that
    /// ran last, and every package install rewrites it. `run` runs a command to its end within a
    /// time limit, giving what it wrote or why it could not be run.
    pub fn version(
        &self,
        run: &dyn Fn(Command, Duration) -> Result<RunOutput, String>,
    ) -> Result<Version, String> {
        let printed = match self.printed_version(run) {
            Ok(version) => return Ok(version),
            Err(why) => why,
        };
        let log = self.log();
        let header = std::fs::File::open(&log).and_then(|file| {
            let mut first = String::new();
            std::io::BufRead::read_line(&mut std::io::BufReader::new(file), &mut first)?;
            Ok(first)
        });
        match header {
            Ok(first) => Rpcs3::version_in(&first)
                .ok_or_else(|| format!("{printed}, and its log names no build")),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Err(format!("{printed}, and it has no log yet (run RPCS3 once)"))
            }
            Err(err) => Err(format!(
                "{printed}, and its log {} cannot be read: {err}",
                log.display()
            )),
        }
    }

    /// Runs `rpcs3 --version`, with RPCS3's own folders moved aside, and reads the build it
    /// prints.
    fn printed_version(
        &self,
        run: &dyn Fn(Command, Duration) -> Result<RunOutput, String>,
    ) -> Result<Version, String> {
        let scratch = tempfile::tempdir()
            .map_err(|err| format!("RPCS3's version cannot be read: no scratch folder: {err}"))?;
        let printed = run(self.version_command(scratch.path()), VERSION_WAIT)
            .map_err(|why| format!("RPCS3's version cannot be read: {why}"))?;
        Rpcs3::version_in(&printed.out).ok_or_else(|| {
            let line = printed
                .out
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .unwrap_or("nothing");
            match &printed.complaint {
                Some(complaint) => format!(
                    "RPCS3's version cannot be read: `rpcs3 --version` printed {line:?} and complained {complaint:?}"
                ),
                None => {
                    format!("RPCS3's version cannot be read: `rpcs3 --version` printed {line:?}")
                }
            }
        })
    }

    /// What prints the version: `rpcs3 --version`, with RPCS3's config and cache folders moved to
    /// `scratch` (an AppImage) or the sandbox's own `/tmp` (the Flatpak), since every start
    /// creates `games.yml` and rewrites the log.
    pub fn version_command(&self, scratch: &Path) -> Command {
        let mut command = Command::new(&self.program);
        match &self.app_id {
            None => {
                command
                    .arg("--version")
                    .env("XDG_CONFIG_HOME", scratch.join("config"))
                    .env("XDG_CACHE_HOME", scratch.join("cache"));
            }
            Some(app_id) => {
                command.arg("run").arg("--command=env").arg(app_id).args([
                    "XDG_CONFIG_HOME=/tmp/emukeep-version/config",
                    "XDG_CACHE_HOME=/tmp/emukeep-version/cache",
                    BINARY,
                    "--version",
                ]);
            }
        }
        command
    }

    /// What installs `package` without a window: `rpcs3 --headless --installpkg <package>`, which
    /// installs that package and nothing else beside it. The Flatpak is let read its folder.
    pub fn install_command(&self, package: &Path) -> Command {
        let mut command = Command::new(&self.program);
        if let Some(app_id) = &self.app_id {
            let mut access = OsString::from("--filesystem=");
            access.push(package.parent().unwrap_or(Path::new("/")));
            access.push(":ro");
            command.arg("run").arg(access).arg(app_id);
        }
        command.arg("--headless").arg("--installpkg").arg(package);
        command
    }
}

impl Rpcs3 {
    /// The build in what `rpcs3 --version` printed (`RPCS3 0.0.42-19759-ffc50905 Alpha`) or in the
    /// first line of RPCS3's log (`RPCS3 v0.0.42-19759-ffc50905 Alpha | master`).
    pub fn version_in(printed: &str) -> Option<Version> {
        printed.lines().find_map(|line| {
            let rest = line
                .trim_start_matches('\u{feff}')
                .trim()
                .strip_prefix("RPCS3 ")?;
            let word = rest.split_whitespace().next()?;
            version::RPCS3
                .scheme
                .parse(word.strip_prefix('v').unwrap_or(word))
        })
    }
}

#[cfg(test)]
mod tests;
