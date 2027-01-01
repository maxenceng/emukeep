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

pub(super) const APP_ID: &str = "org.duckstation.DuckStation";

pub(super) const BINARY: &str = "duckstation-qt";

pub(super) const CONFIG: &str = super::CONFIG;

const APPIMAGE_BINARY: &str = "usr/bin/duckstation-qt";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shipped {
    Patches,
    Cheats,
    DiscSets,
}

impl Shipped {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Patches => "patches.zip",
            Self::Cheats => "cheats.zip",
            Self::DiscSets => "discsets.yaml",
        }
    }

    fn in_image(self) -> &'static str {
        match self {
            Self::Patches => "usr/bin/resources/patches.zip",
            Self::Cheats => "usr/bin/resources/cheats.zip",
            Self::DiscSets => "usr/bin/resources/discsets.yaml",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    AppImage(PathBuf),
    Flatpak(PathBuf),
    Native(PathBuf),
}

#[derive(Debug, Clone)]
pub(super) struct Location {
    pub origin: Origin,
    data_root: PathBuf,
    other_root: Option<PathBuf>,
    deployment: Option<Deployment>,
}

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

    pub fn install(&self, runtime: &dyn AppImageRuntime) -> Install {
        Install {
            kind: self.kind(),
            version: self.version(runtime),
            files: self.files(),
            start: self.start(),
        }
    }

    pub fn start(&self) -> Option<StartCommand> {
        Some(match &self.origin {
            Origin::AppImage(image) => StartCommand::program(image),
            Origin::Flatpak(_) => StartCommand::flatpak(APP_ID, self.deployment.clone()),
            Origin::Native(binary) => StartCommand::program(binary),
        })
    }

    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.config())
    }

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

    pub fn config(&self) -> PathBuf {
        self.data_root.join(CONFIG)
    }

    pub fn other_config(&self) -> Option<PathBuf> {
        self.other_root.as_ref().map(|root| root.join(CONFIG))
    }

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
            self.data_root.join(moved.as_deref().unwrap_or(default))
        };
        Ok(Folders {
            input_profiles: folder("InputProfiles", "inputprofiles"),
            game_settings: folder("GameSettings", "gamesettings"),
            patches: folder("Patches", "patches"),
            cheats: folder("Cheats", "cheats"),
        })
    }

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

fn native_binary(host: &Host) -> Option<PathBuf> {
    host.find_binary(&[BINARY])
}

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
            let packaged = binary.parent().and_then(Path::parent).and_then(|prefix| {
                metainfo::newest_for_app(&prefix.join("share/metainfo"), APP_ID, scheme)
            });
            packaged.or_else(|| binary::version_of(binary))
        }
    }
}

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
