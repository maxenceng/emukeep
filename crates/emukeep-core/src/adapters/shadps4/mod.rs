//! shadPS4: the adapter `apply` writes its patches and settings with ([`Shadps4Adapter`]), and what
//! `import` needs of it ([`Shadps4`]): where an install is (an AppImage in `~/Applications`, or
//! the Flatpak `net.shadps4.shadPS4`), its user dir, the install dirs and addon dir its config
//! names, and whether it runs.
//!
//! shadPS4 keeps its user dir in `$XDG_DATA_HOME/shadPS4` when that variable is absolute, else
//! `~/.local/share/shadPS4`; the Flatpak has its own under `~/.var/app`. Its settings are
//! `config.json` (`General.install_dirs`, a list of `{enabled, path}`, and
//! `General.addon_install_dir`); an install that has not migrated has the older `config.toml`
//! (`installDirs` and `addonInstallDir`) only, which is read when there is no `config.json`.

use std::path::PathBuf;

use super::adapter::{AdapterError, InstallKind, RunState, StartCommand, read_file};
use super::codec::{self, Format};
use super::flatpak::Deployment;
use super::host::Host;
use super::process::{ProcessList, run_state, runs_executable, worse};
use super::serial::Serial;
use super::{appimage, flatpak};
use crate::intent::{NativeKey, Value};

mod adapter;
mod content;
mod index;
mod patch_xml;

pub use adapter::Shadps4Adapter;
pub(super) use adapter::{game_id_problem, game_key_problem};

/// shadPS4's app id: the Flatpak's.
pub const FLATPAK_ID: &str = "net.shadps4.shadPS4";

/// The binary, which is what an AppImage holds and what the Flatpak runs.
const BINARY: &str = "shadps4";

/// The folder of the user dir shadPS4 names itself with.
const FOLDER: &str = "shadPS4";

/// shadPS4 on this machine.
#[derive(Debug, Clone)]
pub struct Shadps4 {
    host: Host,
}

/// One install of shadPS4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadps4Install {
    pub kind: InstallKind,
    /// The AppImage's path, or `flatpak`.
    program: PathBuf,
    /// The folder shadPS4 keeps its settings in.
    pub user_dir: PathBuf,
    /// Where the Flatpak is deployed; `None` for an AppImage.
    deployment: Option<Deployment>,
}

/// One entry of the install dirs: where games are looked for, and whether shadPS4 looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallDir {
    pub path: PathBuf,
    pub enabled: bool,
}

/// What shadPS4's settings say of where games and DLC are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadps4Config {
    /// The file they were read from, or that would hold them.
    pub file: PathBuf,
    pub install_dirs: Vec<InstallDir>,
    pub addon_dir: Option<PathBuf>,
}

impl Shadps4Config {
    /// The install dirs shadPS4 looks in, in the order it lists them.
    pub fn enabled_install_dirs(&self) -> Vec<PathBuf> {
        self.install_dirs
            .iter()
            .filter(|dir| dir.enabled)
            .map(|dir| dir.path.clone())
            .collect()
    }
}

impl Shadps4 {
    pub fn new(host: Host) -> Self {
        Self { host }
    }

    /// Every install, AppImages first (in name order), then the Flatpak of each installation.
    pub fn installs(&self) -> Vec<Shadps4Install> {
        let data = self
            .host
            .absolute_env("XDG_DATA_HOME")
            .unwrap_or_else(|| self.host.home.join(".local/share"));
        let mut found: Vec<Shadps4Install> =
            appimage::named(&self.host.home.join("Applications"), BINARY)
                .into_iter()
                .map(|image| Shadps4Install {
                    kind: InstallKind::AppImage,
                    program: image,
                    user_dir: data.join(FOLDER),
                    deployment: None,
                })
                .collect();
        if let Some(active) = flatpak::active_deployments(&self.host, FLATPAK_ID)
            .into_iter()
            .next()
        {
            found.push(Shadps4Install {
                kind: InstallKind::Flatpak,
                program: self
                    .host
                    .find_binary(&["flatpak"])
                    .unwrap_or_else(|| PathBuf::from("flatpak")),
                user_dir: self
                    .host
                    .home
                    .join(".var/app")
                    .join(FLATPAK_ID)
                    .join("data")
                    .join(FOLDER),
                deployment: Some(active.deployment),
            });
        }
        found
    }

    /// The install `import` uses: the first whose user dir holds a config, as one that has been
    /// run does, else the first.
    pub fn install(&self) -> Result<Shadps4Install, AdapterError> {
        let installs = self.installs();
        installs
            .iter()
            .find(|install| install.has_config())
            .or_else(|| installs.first())
            .cloned()
            .ok_or_else(|| AdapterError::NoInstall {
                target: BINARY.to_owned(),
            })
    }

    /// Whether shadPS4 runs: an AppImage goes by the executable inside it, the Flatpak by its app
    /// id.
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

impl Shadps4Install {
    fn has_config(&self) -> bool {
        self.user_dir.join("config.json").is_file() || self.user_dir.join("config.toml").is_file()
    }

    /// How the install is started: the AppImage itself, or `flatpak run`.
    pub fn start(&self) -> StartCommand {
        match self.kind {
            InstallKind::Flatpak => StartCommand::flatpak(FLATPAK_ID, self.deployment.clone()),
            _ => StartCommand::program(&self.program),
        }
    }

    /// The install as `doctor` names it: the AppImage's path, or the Flatpak's id.
    pub fn describe(&self) -> String {
        match self.kind {
            InstallKind::Flatpak => format!("the Flatpak {FLATPAK_ID}"),
            _ => self.program.display().to_string(),
        }
    }

    /// The install dirs and addon dir the settings name: `config.json`, else `config.toml`. No
    /// settings file names nothing; one that cannot be read or parsed is the error, never taken
    /// for none.
    pub fn config(&self) -> Result<Shadps4Config, AdapterError> {
        let json = self.user_dir.join("config.json");
        match read_file(BINARY, "config.json", &json) {
            Ok(text) => return from_json(&json, &text),
            Err(AdapterError::NotFound { .. }) => {}
            Err(err) => return Err(err),
        }
        let toml = self.user_dir.join("config.toml");
        match read_file(BINARY, "config.toml", &toml) {
            Ok(text) => from_toml(&toml, &text),
            Err(AdapterError::NotFound { .. }) => Ok(Shadps4Config {
                file: json,
                install_dirs: Vec::new(),
                addon_dir: None,
            }),
            Err(err) => Err(err),
        }
    }
}

fn from_json(file: &std::path::Path, text: &str) -> Result<Shadps4Config, AdapterError> {
    let doc = codec::open(Format::Json, "config.json", text)?;
    let mut paths: std::collections::BTreeMap<usize, (Option<String>, bool)> =
        std::collections::BTreeMap::new();
    for key in doc.keys() {
        let Some(section) = key.section.as_deref() else {
            continue;
        };
        let Some(rest) = section.strip_prefix("General/install_dirs") else {
            continue;
        };
        // An item is `{enabled, path}` (section `General/install_dirs/<n>`), or a plain path
        // (key `<n>` of `General/install_dirs`), which is enabled.
        let (index, name) = match rest.strip_prefix('/') {
            Some(index) => (index, key.key.as_str()),
            None if rest.is_empty() => (key.key.as_str(), ""),
            None => continue,
        };
        let Ok(index) = index.parse::<usize>() else {
            continue;
        };
        let value = doc.get(&key)?;
        let entry = paths.entry(index).or_insert((None, true));
        match (name, value) {
            ("" | "path", Some(Value::String(path))) => entry.0 = Some(path),
            ("enabled", Some(Value::Boolean(on))) => entry.1 = on,
            _ => {}
        }
    }
    let install_dirs = paths
        .into_values()
        .filter_map(|(path, enabled)| {
            path.filter(|path| !path.is_empty()).map(|path| InstallDir {
                path: PathBuf::from(path),
                enabled,
            })
        })
        .collect();
    let addon = doc.get(&NativeKey::new(
        "config.json",
        Some("General"),
        "addon_install_dir",
    ))?;
    Ok(Shadps4Config {
        file: file.to_owned(),
        install_dirs,
        addon_dir: match addon {
            Some(Value::String(path)) if !path.is_empty() => Some(PathBuf::from(path)),
            _ => None,
        },
    })
}

/// The older settings: `installDirs` (paths, or `{path, enabled}` tables) with an optional
/// parallel `installDirsEnabled`, and `addonInstallDir`, in `[General]` or at the top.
fn from_toml(file: &std::path::Path, text: &str) -> Result<Shadps4Config, AdapterError> {
    let doc = toml_edit::Document::parse(text).map_err(|err| AdapterError::Io {
        path: file.to_owned(),
        message: err.to_string(),
    })?;
    let find = |key: &str| {
        doc.get("General")
            .and_then(|general| general.get(key))
            .or_else(|| doc.get(key))
    };
    let enabled: Vec<bool> = find("installDirsEnabled")
        .and_then(toml_edit::Item::as_array)
        .map(|list| list.iter().map(|on| on.as_bool().unwrap_or(true)).collect())
        .unwrap_or_default();
    let install_dirs = find("installDirs")
        .and_then(toml_edit::Item::as_array)
        .map(|list| {
            list.iter()
                .enumerate()
                .filter_map(|(at, entry)| {
                    let (path, own) = match entry {
                        toml_edit::Value::String(path) => (path.value().as_str(), None),
                        toml_edit::Value::InlineTable(entry) => (
                            entry.get("path")?.as_str()?,
                            entry.get("enabled").and_then(toml_edit::Value::as_bool),
                        ),
                        _ => return None,
                    };
                    (!path.is_empty()).then(|| InstallDir {
                        path: PathBuf::from(path),
                        enabled: own.or_else(|| enabled.get(at).copied()).unwrap_or(true),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let addon_dir = find("addonInstallDir")
        .and_then(toml_edit::Item::as_str)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    Ok(Shadps4Config {
        file: file.to_owned(),
        install_dirs,
        addon_dir,
    })
}

#[cfg(test)]
mod tests;
