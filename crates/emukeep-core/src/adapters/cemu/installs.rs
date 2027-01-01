//! Finding Cemu's installs and, for each, where its files are.
//!
//! Cemu keeps its config in `$XDG_CONFIG_HOME/Cemu` and its data (graphic packs, the MLC) in
//! `$XDG_DATA_HOME/Cemu`, each variable when it is set and not empty, else `~/.config` and
//! `~/.local/share` (`CemuApp::DeterminePaths`); the Flatpak has its own under `~/.var/app`.
//! What Cemu ships (`gameProfiles/default`) is in `share/Cemu` of the install. Portable mode (a
//! `portable` folder beside the executable) is not followed.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::binary;
use crate::adapters::Deployment;
use crate::adapters::build::{self, Shape};
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, Shipped, StartCommand,
    appimage, files, flatpak, metainfo,
};

/// Cemu's app id: the Flatpak's, and what its metainfo file is named after in a Flathub build.
pub(super) const FLATPAK_ID: &str = "info.cemu.Cemu";

/// The binary of an AppImage and of a distribution's package, which names the process too.
pub(super) const BINARY: &str = "Cemu";

/// The names a native Cemu goes by on `PATH`, in the order tried.
pub(super) const NATIVE_NAMES: [&str; 2] = [BINARY, "cemu"];

/// The binary inside an AppImage, which holds the build's version.
const APPIMAGE_BINARY: &str = "usr/bin/Cemu";

/// The logical file of the main config.
pub(super) const CONFIG: &str = "settings.xml";

/// The logical files of the controller profiles, in the folder of their name.
pub(super) const PROFILES: &str = "controllerProfiles";

/// Where an install is, which says where its version and what it ships are.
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
        host.path_env(variable)
            .unwrap_or_else(|| host.home.join(fallback))
            .join("Cemu")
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
    let mut found: Vec<Location> = appimage::named(&host.home.join("Applications"), "cemu")
        .into_iter()
        .map(|image| on_host(Origin::AppImage(image)))
        .collect();
    let sandbox = host.home.join(".var/app").join(FLATPAK_ID);
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            config_root: sandbox.join("config/Cemu"),
            data_folder: sandbox.join("data/Cemu"),
        });
    }
    if let Some(binary) = host.find_binary(&NATIVE_NAMES) {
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
        (CONFIG, self.config_root.join(CONFIG))
    }

    /// The files of the install: `settings.xml` and the controller profiles there are.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        files.insert(CONFIG.to_owned(), self.config_root.join(CONFIG));
        for path in files::with_extension(&self.config_root.join(PROFILES), "xml") {
            if let Some(name) = path.file_name().and_then(OsStr::to_str) {
                files.insert(format!("{PROFILES}/{name}"), path.clone());
            }
        }
        files
    }

    /// Where Cemu reads a game's own profile from: `gameProfiles/<title id>.ini` of the config
    /// folder.
    pub fn game_file(&self, id: &str) -> PathBuf {
        self.config_root
            .join("gameProfiles")
            .join(format!("{id}.ini"))
    }

    /// Where the game profiles are: `gameProfiles/` of the config folder.
    pub fn game_profiles(&self) -> PathBuf {
        self.config_root.join("gameProfiles")
    }

    /// Where the controller profiles are: `controllerProfiles/` of the config folder.
    pub fn controller_profiles(&self) -> PathBuf {
        self.config_root.join(PROFILES)
    }

    /// The main config, `settings.xml`.
    pub fn config_file(&self) -> PathBuf {
        self.config_root.join(CONFIG)
    }

    /// Cemu's data folder, which holds `graphicPacks/`.
    pub fn data_folder(&self) -> &Path {
        &self.data_folder
    }

    /// The profile Cemu ships for the title `id`: `gameProfiles/default/<id>.ini` of its share
    /// folder. `None` when Cemu ships none for the title. A profile that is there and cannot be
    /// read is an error: starting from nothing would drop the settings the title needs.
    pub fn shipped_profile(
        &self,
        runtime: &dyn AppImageRuntime,
        id: &str,
    ) -> Result<Option<String>, AdapterError> {
        let member = format!("share/Cemu/gameProfiles/default/{id}.ini");
        match &self.origin {
            Origin::AppImage(image) => {
                let inside = format!("usr/{member}");
                let extracted =
                    appimage::extract(runtime, image, &inside).map_err(|err| AdapterError::Io {
                        path: image.clone(),
                        message: err.to_string(),
                    })?;
                read_shipped(&extracted.root().join(inside))
            }
            Origin::Flatpak(files) => read_shipped(&files.join(member)),
            Origin::Native(binary) => {
                // A link on `PATH` is not beside what Cemu ships: the binary it leads to is.
                let binary = fs::canonicalize(binary).map_err(|err| io_error(binary, &err))?;
                let prefix = binary.parent().and_then(Path::parent).unwrap_or(&binary);
                read_shipped(&prefix.join(member))
            }
        }
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
    }
}

fn io_error(path: &Path, err: &std::io::Error) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: err.to_string(),
    }
}

/// The text of a file Cemu ships; `None` when it is not there. Cemu reads bytes, and two profiles
/// it ships have a comment that is not UTF-8: such a byte is replaced, as only a comment has one.
fn read_shipped(path: &Path) -> Result<Option<String>, AdapterError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(path, &err)),
    }
}

/// The version of what `origin` is: the same for an install of the user's and a build to probe.
fn version_of(origin: &Origin, runtime: &dyn AppImageRuntime) -> Option<Version> {
    match origin {
        Origin::AppImage(image) => {
            let extracted = appimage::extract(runtime, image, APPIMAGE_BINARY).ok()?;
            binary::version_of(&extracted.root().join(APPIMAGE_BINARY))
        }
        Origin::Flatpak(files) => metainfo::newest_for_app(
            &files.join("share/metainfo"),
            FLATPAK_ID,
            VersionScheme::Dotted,
        ),
        Origin::Native(binary) => binary::version_of(binary),
    }
}

/// The build at `path`: an AppImage, a Flatpak app folder, or an unpacked folder holding the
/// executable, with its version read as an install's is.
pub(super) fn read_build(
    path: &Path,
    runtime: &dyn AppImageRuntime,
) -> Result<Build, AdapterError> {
    let shape = build::shape(path, &NATIVE_NAMES, &[FLATPAK_ID])?;
    Ok(shape.build(InstallKind::Native, |shape| {
        let origin = match shape {
            Shape::AppImage(image) => Origin::AppImage(image.clone()),
            Shape::Flatpak { files, .. } => Origin::Flatpak(files.clone()),
            Shape::Folder { executable, .. } => Origin::Native(executable.clone()),
        };
        version_of(&origin, runtime)
    }))
}
