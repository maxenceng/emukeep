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

pub const FLATPAK_ID: &str = "net.rpcs3.RPCS3";

const BINARY: &str = "rpcs3";

const VFS: &str = "vfs.yml";

const DEFAULT_HDD0: &str = "$(EmulatorDir)dev_hdd0/";

pub const VERSION_WAIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub out: String,
    pub complaint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Rpcs3 {
    host: Host,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rpcs3Install {
    pub kind: InstallKind,
    program: PathBuf,
    app_id: Option<String>,
    pub config: PathBuf,
    cache: PathBuf,
    deployment: Option<Deployment>,
}

impl Rpcs3 {
    pub fn new(host: Host) -> Self {
        Self { host }
    }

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

    pub fn start(&self) -> StartCommand {
        match &self.app_id {
            None => StartCommand::program(&self.program),
            Some(app_id) => StartCommand::flatpak(app_id, self.deployment.clone()),
        }
    }

    pub fn describe(&self) -> String {
        match self.kind {
            InstallKind::Flatpak => format!("the Flatpak {FLATPAK_ID}"),
            _ => self.program.display().to_string(),
        }
    }

    pub fn log(&self) -> PathBuf {
        self.cache.join("RPCS3.log")
    }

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
