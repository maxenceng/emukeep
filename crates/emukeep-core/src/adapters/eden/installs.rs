//! Finding Eden's installs and, for each, where its files are.
//!
//! Eden keeps its config in `$XDG_CONFIG_HOME/eden` when that variable is absolute, else
//! `~/.config/eden`, and everything else (keys, mods, saves) in `$XDG_DATA_HOME/eden`, else
//! `~/.local/share/eden` (`Common::FS::PathManagerImpl::Reinitialize`); the Flatpak has its own
//! under `~/.var/app`. `qt-config.ini [Data%20Storage] load_directory` may move the mods folder.
//! Portable mode (a `user` folder in the working directory) is not followed.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::binary;
use crate::adapters::Deployment;
use crate::adapters::build::{self, Shape};
use crate::adapters::codec::{self, Format};
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, Shipped, StartCommand,
    appimage, files, flatpak, metainfo,
};
use crate::intent::{NativeKey, Value};

/// Eden's app id: the Flatpak's, and what its metainfo file is named after in a Flathub build.
pub(super) const FLATPAK_ID: &str = "dev.eden_emu.eden";

/// The app ids Eden's own metainfo has had: the tags before 0.0.4 name it after `org.eden_emu`.
const APP_IDS: [&str; 2] = [FLATPAK_ID, "org.eden_emu.eden"];

/// The binary, which is what a native install and an AppImage hold.
pub(super) const BINARY: &str = "eden";

/// The logical file of the main config.
pub(super) const CONFIG: &str = super::CONFIG;

/// The metainfo of an AppImage, and the pattern that unpacks it.
const APPIMAGE_METAINFO: &str = "usr/share/metainfo/*.xml";

/// The binary inside an AppImage, which holds the build's text, in the order tried: under `usr/`
/// as a classic AppDir lays it out, then `shared/bin`, where a sharun bundle (Eden's official
/// AppImages, 0.2.1 among them) keeps the build behind its `bin/eden` launcher.
const APPIMAGE_BINARIES: [&str; 2] = ["usr/bin/eden", "shared/bin/eden"];

/// Where an install is, which says where its version is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    AppImage(PathBuf),
    /// The `files` dir of the app's active deployment: its `/app`.
    Flatpak(PathBuf),
    /// The binary as found on `PATH`.
    Native(PathBuf),
}

/// An install as far as it can be told without reading its version, which for an AppImage means
/// running it.
#[derive(Debug, Clone)]
pub(super) struct Location {
    pub origin: Origin,
    config_root: PathBuf,
    data_folder: PathBuf,
    /// Where the app is deployed, for a Flatpak.
    deployment: Option<Deployment>,
}

pub(super) fn locations(host: &Host) -> Vec<Location> {
    let xdg = |variable: &str, fallback: &str| {
        host.absolute_env(variable)
            .unwrap_or_else(|| host.home.join(fallback))
            .join("eden")
    };
    let (config_root, data_folder) = (
        xdg("XDG_CONFIG_HOME", ".config"),
        xdg("XDG_DATA_HOME", ".local/share"),
    );
    let on_host = |origin| Location {
        deployment: None,
        origin,
        config_root: config_root.clone(),
        data_folder: data_folder.clone(),
    };
    let mut found: Vec<Location> = appimage::named(&host.home.join("Applications"), "eden")
        .into_iter()
        .map(|image| on_host(Origin::AppImage(image)))
        .collect();
    let sandbox = host.home.join(".var/app").join(FLATPAK_ID);
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            config_root: sandbox.join("config/eden"),
            data_folder: sandbox.join("data/eden"),
        });
    }
    if let Some(binary) = host.find_binary(&[BINARY]) {
        found.push(on_host(Origin::Native(binary)));
    }
    found
}

impl Located for Location {
    fn kind(&self) -> InstallKind {
        Location::kind(self)
    }

    fn settings(&self) -> (&'static str, PathBuf) {
        Location::settings(self)
    }

    fn install(&self, runtime: &dyn AppImageRuntime) -> Install {
        Location::install(self, runtime)
    }
}

impl Location {
    /// What the install ships that SDL can be loaded from: a Flatpak's `/app`. An AppImage is not
    /// unpacked, and a native install's libraries are the system's.
    pub fn shipped(&self) -> Shipped {
        match &self.origin {
            Origin::Flatpak(files) => Shipped::Flatpak {
                app_id: FLATPAK_ID.to_owned(),
                files: files.clone(),
            },
            Origin::AppImage(_) | Origin::Native(_) => Shipped::Nothing,
        }
    }

    pub fn kind(&self) -> InstallKind {
        match self.origin {
            Origin::AppImage(_) => InstallKind::AppImage,
            Origin::Flatpak(_) => InstallKind::Flatpak,
            Origin::Native(_) => InstallKind::Native,
        }
    }

    /// The install, with its version read: for an AppImage that runs its own runtime.
    pub fn install(&self, runtime: &dyn AppImageRuntime) -> Install {
        Install {
            kind: self.kind(),
            version: self.version(runtime),
            files: self.files(),
            start: self.start(),
        }
    }

    /// How the install is started: the AppImage itself, `flatpak run`, or the binary on `PATH`.
    pub fn start(&self) -> Option<StartCommand> {
        Some(match &self.origin {
            Origin::AppImage(image) => StartCommand::program(image),
            Origin::Flatpak(_) => StartCommand::flatpak(FLATPAK_ID, self.deployment.clone()),
            Origin::Native(binary) => StartCommand::program(binary),
        })
    }

    /// The settings file every install has, by its logical name.
    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.config())
    }

    /// The files of the install: `qt-config.ini` and the input profiles there are.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        files.insert(CONFIG.to_owned(), self.config());
        for path in files::ini_files(&self.config_root.join("input")) {
            if let Some(name) = path.file_name().and_then(OsStr::to_str) {
                files.insert(format!("input/{name}"), path.clone());
            }
        }
        files
    }

    /// The folder Eden keeps its config in.
    pub fn config_folder(&self) -> &Path {
        &self.config_root
    }

    /// The `qt-config.ini` emukeep writes.
    pub fn config(&self) -> PathBuf {
        self.config_root.join(CONFIG)
    }

    /// The user's keys, which Eden asks for on every start without them: `keys` of the data
    /// folder.
    pub fn keys(&self) -> PathBuf {
        self.data_folder.join("keys")
    }

    /// Where Eden reads a game's own settings from: `custom/<TITLEID>.ini`.
    pub fn game_file(&self, id: &str) -> PathBuf {
        self.config_root.join("custom").join(format!("{id}.ini"))
    }

    /// The folder that holds a folder of mods for each game: `load` of the data folder, unless
    /// `qt-config.ini [Data%20Storage] load_directory` moves it. A key or a file that is not there
    /// means the default, and so does an empty value or a value Eden ignores (`\default=true`).
    /// A file that is there and cannot be read is an error: guessing the default would put mods
    /// where Eden does not look. `staged` is the config as the run leaves it, when the run stages
    /// it, so a run that moves the folder places its mods in the new one.
    pub fn load_folder(&self, staged: Option<&str>) -> Result<PathBuf, AdapterError> {
        let path = self.config();
        let text = match staged
            .map(str::to_owned)
            .map_or_else(|| fs::read_to_string(&path), Ok)
        {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => {
                return Err(AdapterError::Io {
                    path,
                    message: err.to_string(),
                });
            }
        };
        let key = NativeKey::new(CONFIG, Some("Data%20Storage"), "load_directory");
        let moved = codec::open(Format::QtIni, CONFIG, &text)?.get(&key)?;
        Ok(match moved {
            Some(Value::String(moved)) if !moved.is_empty() => self.data_folder.join(moved),
            _ => self.data_folder.join("load"),
        })
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
    }
}

/// The newest release Eden's metainfo in `dir` lists, under either app id it has had.
fn newest_in(dir: &Path) -> Option<Version> {
    APP_IDS
        .iter()
        .filter_map(|id| metainfo::newest_for_app(dir, id, VersionScheme::DottedRc))
        .max()
}

/// The version of what `origin` is: the same for an install of the user's and a build to probe.
fn version_of(origin: &Origin, runtime: &dyn AppImageRuntime) -> Option<Version> {
    match origin {
        Origin::AppImage(image) => {
            let listed = appimage::extract(runtime, image, APPIMAGE_METAINFO)
                .ok()
                .and_then(|extracted| newest_in(&extracted.root().join("usr/share/metainfo")));
            listed.or_else(|| {
                APPIMAGE_BINARIES.iter().find_map(|inside| {
                    let extracted = appimage::extract(runtime, image, inside).ok()?;
                    binary::version_of(&extracted.root().join(inside))
                })
            })
        }
        Origin::Flatpak(files) => newest_in(&files.join("share/metainfo")),
        Origin::Native(binary) => {
            // The metainfo is where a package puts it, beside `bin`, wherever a link goes.
            let packaged = binary
                .parent()
                .and_then(Path::parent)
                .and_then(|prefix| newest_in(&prefix.join("share/metainfo")));
            packaged.or_else(|| binary::version_of(binary))
        }
    }
}

/// The build at `path`: an AppImage, a Flatpak app folder, or an unpacked folder holding the
/// executable, with its version read as an install's is.
pub(super) fn read_build(
    path: &Path,
    runtime: &dyn AppImageRuntime,
) -> Result<Build, AdapterError> {
    let shape = build::shape(path, &[BINARY], &APP_IDS)?;
    Ok(shape.build(InstallKind::Native, |shape| {
        let origin = match shape {
            Shape::AppImage(image) => Origin::AppImage(image.clone()),
            Shape::Flatpak { files, .. } => Origin::Flatpak(files.clone()),
            Shape::Folder { executable, .. } => Origin::Native(executable.clone()),
        };
        version_of(&origin, runtime)
    }))
}
