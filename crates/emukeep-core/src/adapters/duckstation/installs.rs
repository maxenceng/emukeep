//! Finding DuckStation's installs and, for each, where its files are.
//!
//! DuckStation keeps its data in a data root: `$XDG_CONFIG_HOME/duckstation` when that variable
//! is absolute, else `~/.local/share/duckstation` (`Core::SetDataRoot`); the Flatpak has its own
//! under `~/.var/app`. `settings.ini` is in it, and so are the folders for game settings, input
//! profiles, patches and cheats unless `settings.ini [Folders]` moves them. Portable mode, which
//! is a `portable.txt` or a `settings.ini` beside the AppImage, is not followed.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::{binary, ini};
use crate::adapters::Deployment;
use crate::adapters::Shipped as SdlShipped;
use crate::adapters::build::{self, Shape};
use crate::adapters::content::Resource;
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, StartCommand, appimage,
    files, flatpak, metainfo,
};

/// DuckStation's app id: the Flatpak's, and what its metainfo file is named after.
pub(super) const APP_ID: &str = "org.duckstation.DuckStation";

/// The binary of the Qt build, which is what a native install and an AppImage hold.
pub(super) const BINARY: &str = "duckstation-qt";

/// The logical file of the main config.
pub(super) const CONFIG: &str = super::CONFIG;

/// The binary inside an AppImage, which holds the build's text.
const APPIMAGE_BINARY: &str = "usr/bin/duckstation-qt";

/// What an install ships beside its binary, in the `resources` folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shipped {
    /// The patches, `patches.zip`: a `<SERIAL>.cht` each.
    Patches,
    /// The cheats, `cheats.zip`.
    Cheats,
    /// Which games are discs of one set.
    DiscSets,
}

impl Shipped {
    /// The file's name in the install's `resources` folder.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Patches => "patches.zip",
            Self::Cheats => "cheats.zip",
            Self::DiscSets => "discsets.yaml",
        }
    }

    /// The path of the file inside an AppImage, which a `&'static str` names.
    fn in_image(self) -> &'static str {
        match self {
            Self::Patches => "usr/bin/resources/patches.zip",
            Self::Cheats => "usr/bin/resources/cheats.zip",
            Self::DiscSets => "usr/bin/resources/discsets.yaml",
        }
    }
}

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
    data_root: PathBuf,
    /// The data root DuckStation reads on the other side of `XDG_CONFIG_HOME`, which a tool that
    /// does not look at the variable may write to; none for the Flatpak, whose variable is its own.
    other_root: Option<PathBuf>,
    /// Where the app is deployed, for a Flatpak.
    deployment: Option<Deployment>,
}

/// The folders DuckStation reads per-game files from, where `settings.ini [Folders]` has moved
/// them or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Folders {
    pub input_profiles: PathBuf,
    pub game_settings: PathBuf,
    pub patches: PathBuf,
    pub cheats: PathBuf,
}

pub(super) fn locations(host: &Host) -> Vec<Location> {
    let local = host.home.join(".local/share/duckstation");
    let (root, other) = match host.absolute_env("XDG_CONFIG_HOME") {
        Some(config) => (config.join("duckstation"), local),
        None => (local, host.home.join(".config/duckstation")),
    };
    let mut found = Vec::new();
    for image in appimage::named(&host.home.join("Applications"), "duckstation") {
        found.push(Location {
            deployment: None,
            origin: Origin::AppImage(image),
            data_root: root.clone(),
            other_root: Some(other.clone()),
        });
    }
    for active in flatpak::active_deployments(host, APP_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            data_root: host
                .home
                .join(".var/app")
                .join(APP_ID)
                .join("config/duckstation"),
            other_root: None,
        });
    }
    if let Some(binary) = native_binary(host) {
        found.push(Location {
            deployment: None,
            origin: Origin::Native(binary),
            data_root: root,
            other_root: Some(other),
        });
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
    pub fn sdl_shipped(&self) -> SdlShipped {
        match &self.origin {
            Origin::Flatpak(files) => SdlShipped::Flatpak {
                app_id: APP_ID.to_owned(),
                files: files.clone(),
            },
            Origin::AppImage(_) | Origin::Native(_) => SdlShipped::Nothing,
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
            Origin::Flatpak(_) => StartCommand::flatpak(APP_ID, self.deployment.clone()),
            Origin::Native(binary) => StartCommand::program(binary),
        })
    }

    /// The settings file every install has, by its logical name.
    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.config())
    }

    /// The files of the install. Where the input profiles are is not known when
    /// `settings.ini` cannot be read, so none is listed then.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        files.insert(CONFIG.to_owned(), self.config());
        let profiles = self
            .folders()
            .map(|folders| files::ini_files(&folders.input_profiles))
            .unwrap_or_default();
        for path in profiles {
            if let Some(name) = path.file_name().and_then(OsStr::to_str) {
                files.insert(format!("inputprofiles/{name}"), path.clone());
            }
        }
        files
    }

    /// The `settings.ini` emukeep writes.
    pub fn config(&self) -> PathBuf {
        self.data_root.join(CONFIG)
    }

    /// The `settings.ini` of the other data root, when there is one to be.
    pub fn other_config(&self) -> Option<PathBuf> {
        self.other_root.as_ref().map(|root| root.join(CONFIG))
    }

    /// The folders, as `settings.ini` has them. A key or a file that is not there means
    /// DuckStation's default folder, and so does an empty value. A file that is there and cannot
    /// be read is an error: guessing the default would put a game's files where DuckStation does
    /// not look.
    pub fn folders(&self) -> Result<Folders, AdapterError> {
        let path = self.config();
        let config = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => {
                return Err(AdapterError::Io {
                    path,
                    message: err.to_string(),
                });
            }
        };
        let folder = |key: &str, default: &str| {
            let moved = ini::first(&config, "Folders", key).filter(|path| !path.is_empty());
            // As DuckStation resolves it (`LoadPathFromSettings`): an absolute path stays, any
            // other is under the data root.
            self.data_root.join(moved.as_deref().unwrap_or(default))
        };
        Ok(Folders {
            input_profiles: folder("InputProfiles", "inputprofiles"),
            game_settings: folder("GameSettings", "gamesettings"),
            patches: folder("Patches", "patches"),
            cheats: folder("Cheats", "cheats"),
        })
    }

    /// Where the install keeps `shipped`. DuckStation looks for `resources` in the folder of its
    /// own binary, where a link to it leads (`Core::SetAppRootAndResources`), and the Flatpak
    /// unpacks the AppImage into `/app/squashfs-root`.
    pub fn resource(&self, shipped: Shipped) -> Resource {
        match &self.origin {
            Origin::AppImage(image) => Resource::InImage {
                image: image.clone(),
                member: shipped.in_image(),
            },
            Origin::Flatpak(files) => Resource::File(
                files
                    .join("squashfs-root/usr/bin/resources")
                    .join(shipped.name()),
            ),
            Origin::Native(binary) => {
                let real = binary.canonicalize().unwrap_or_else(|_| binary.clone());
                let beside = real.parent().unwrap_or(Path::new(""));
                Resource::File(beside.join("resources").join(shipped.name()))
            }
        }
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
    }
}

/// The binary of a native install, found in the first directory of `PATH` that holds it.
fn native_binary(host: &Host) -> Option<PathBuf> {
    host.find_binary(&[BINARY])
}

/// The version of what `origin` is: the same for an install of the user's and a build to probe.
fn version_of(origin: &Origin, runtime: &dyn AppImageRuntime) -> Option<Version> {
    let scheme = VersionScheme::CommitsSinceTag;
    match origin {
        Origin::AppImage(image) => {
            let extracted = appimage::extract(runtime, image, APPIMAGE_BINARY).ok()?;
            binary::version_of(&extracted.root().join(APPIMAGE_BINARY))
        }
        Origin::Flatpak(files) => {
            metainfo::newest_for_app(&files.join("share/metainfo"), APP_ID, scheme)
        }
        Origin::Native(binary) => {
            // The metainfo is where a package puts it, beside `bin`, wherever a link goes.
            let packaged = binary.parent().and_then(Path::parent).and_then(|prefix| {
                metainfo::newest_for_app(&prefix.join("share/metainfo"), APP_ID, scheme)
            });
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
    let shape = build::shape(path, &[BINARY], &[APP_ID])?;
    Ok(shape.build(InstallKind::Native, |shape| {
        let origin = match shape {
            Shape::AppImage(image) => Origin::AppImage(image.clone()),
            Shape::Flatpak { files, .. } => Origin::Flatpak(files.clone()),
            Shape::Folder { executable, .. } => Origin::Native(executable.clone()),
        };
        version_of(&origin, runtime)
    }))
}
