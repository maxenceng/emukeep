//! Finding Azahar's installs and, for each, where its files are.
//!
//! Azahar keeps its config in `$XDG_CONFIG_HOME/azahar-emu`, else `~/.config/azahar-emu`, and
//! everything else (cheats, mods, textures, the NAND and the SD card) in
//! `$XDG_DATA_HOME/azahar-emu`, else `~/.local/share/azahar-emu` (`FileUtil::GetUserDirectory`
//! and `FileUtil::SetUserPath` in `common/file_util.cpp`); the Flatpak has its own under
//! `~/.var/app`. Portable mode (a `user` folder in the working directory) is not followed, and
//! neither are the Citra and Lime3DS folders.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::binary;
use crate::adapters::Deployment;
use crate::adapters::build::{self, Shape};
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, Shipped, StartCommand,
    appimage, flatpak, metainfo,
};

/// Azahar's app id: the Flatpak's, and what its metainfo file is named after.
pub(super) const FLATPAK_ID: &str = "org.azahar_emu.Azahar";

/// The binary, which is what a native install and an AppImage hold.
pub(super) const BINARY: &str = "azahar";

/// The logical file of the main config.
pub(super) const CONFIG: &str = super::CONFIG;

/// The binary inside an AppImage, which holds the build's text. An AppImage carries no metainfo.
const APPIMAGE_BINARY: &str = "usr/bin/azahar";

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
/// running its runtime.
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
            .join("azahar-emu")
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
    let mut found: Vec<Location> = appimage::named(&host.home.join("Applications"), "azahar")
        .into_iter()
        .map(|image| on_host(Origin::AppImage(image)))
        .collect();
    let sandbox = host.home.join(".var/app").join(FLATPAK_ID);
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            config_root: sandbox.join("config/azahar-emu"),
            data_folder: sandbox.join("data/azahar-emu"),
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

    /// The folder Azahar keeps everything but its config in.
    pub fn data_folder(&self) -> &Path {
        &self.data_folder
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

    /// The files of the install: `qt-config.ini` is the only one Azahar has.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        BTreeMap::from([(CONFIG.to_owned(), self.config())])
    }

    /// The `qt-config.ini` emukeep writes.
    pub fn config(&self) -> PathBuf {
        self.config_root.join(CONFIG)
    }

    /// Where Azahar reads a game's own settings from: `custom/<TITLEID>.ini` of the config
    /// folder.
    pub fn game_file(&self, id: &str) -> PathBuf {
        self.config_root.join("custom").join(format!("{id}.ini"))
    }

    /// Where Azahar reads a game's cheats from: `cheats/<TITLEID>.txt` of the data folder.
    pub fn cheats(&self, id: &str) -> PathBuf {
        self.data_folder.join("cheats").join(format!("{id}.txt"))
    }

    /// The folder Azahar reads a game's mods or textures from: `load/<kind>/<TITLEID>` of the data
    /// folder.
    pub fn load_folder(&self, kind: &str, id: &str) -> PathBuf {
        self.data_folder.join("load").join(kind).join(id)
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
    }
}

/// The newest release the Azahar metainfo in `dir` lists.
fn newest_in(dir: &Path) -> Option<Version> {
    metainfo::newest_for_app(dir, FLATPAK_ID, VersionScheme::DottedPre)
}

/// The version of what `origin` is: the same for an install of the user's and a build to probe.
fn version_of(origin: &Origin, runtime: &dyn AppImageRuntime) -> Option<Version> {
    match origin {
        Origin::AppImage(image) => {
            let extracted = appimage::extract(runtime, image, APPIMAGE_BINARY).ok()?;
            binary::version_of(&extracted.root().join(APPIMAGE_BINARY))
        }
        Origin::Flatpak(files) => newest_in(&files.join("share/metainfo"))
            .or_else(|| binary::version_of(&files.join("bin").join(BINARY))),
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
    let shape = build::shape(path, &[BINARY], &[FLATPAK_ID])?;
    Ok(shape.build(InstallKind::Native, |shape| {
        let origin = match shape {
            Shape::AppImage(image) => Origin::AppImage(image.clone()),
            Shape::Flatpak { files, .. } => Origin::Flatpak(files.clone()),
            Shape::Folder { executable, .. } => Origin::Native(executable.clone()),
        };
        version_of(&origin, runtime)
    }))
}
