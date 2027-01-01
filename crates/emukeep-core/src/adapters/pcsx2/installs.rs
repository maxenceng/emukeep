use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::ini;
use crate::adapters::Deployment;
use crate::adapters::build::{self, Shape};
use crate::adapters::content::Resource;
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, Shipped, StartCommand,
    appimage, files, flatpak, metainfo,
};

pub(super) const FLATPAK_ID: &str = "net.pcsx2.PCSX2";

pub(super) const BINARY: &str = "pcsx2-qt";

pub(super) const CONFIG: &str = "PCSX2.ini";

const APPIMAGE_METAINFO: &str = "usr/share/metainfo/*.xml";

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
    binary: Option<PathBuf>,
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
    let mut found = Vec::new();
    let xdg_root = host
        .absolute_env("XDG_CONFIG_HOME")
        .unwrap_or_else(|| host.home.join(".config"))
        .join("PCSX2");
    for image in appimage::named(&host.home.join("Applications"), "pcsx2") {
        found.push(Location {
            deployment: None,
            origin: Origin::AppImage(image),
            data_root: xdg_root.clone(),
            binary: None,
        });
    }
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            data_root: host
                .home
                .join(".var/app")
                .join(FLATPAK_ID)
                .join("config/PCSX2"),
            binary: None,
        });
    }
    if let Some(binary) = host.find_binary(&[BINARY])
        && let Some(prefix) = prefix_of(&binary)
    {
        found.push(Location {
            deployment: None,
            origin: Origin::Native(prefix),
            data_root: xdg_root,
            binary: Some(binary),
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

    pub fn install(&self, runtime: &dyn AppImageRuntime) -> Install {
        Install {
            kind: self.kind(),
            version: self.version(runtime),
            files: self.files(),
            start: self.start(),
        }
    }

    pub fn start(&self) -> Option<StartCommand> {
        match &self.origin {
            Origin::AppImage(image) => Some(StartCommand::program(image)),
            Origin::Flatpak(_) => Some(StartCommand::flatpak(FLATPAK_ID, self.deployment.clone())),
            Origin::Native(_) => self.binary.as_ref().map(StartCommand::program),
        }
    }

    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.data_root.join("inis").join(CONFIG))
    }

    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        files.insert(CONFIG.to_owned(), self.data_root.join("inis").join(CONFIG));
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

    pub fn folders(&self) -> Result<Folders, AdapterError> {
        let path = self.data_root.join("inis").join(CONFIG);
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
            let moved = ini::values(&config, "Folders", key)
                .next()
                .filter(|path| !path.is_empty());
            self.data_root.join(moved.unwrap_or(default))
        };
        Ok(Folders {
            input_profiles: folder("InputProfiles", "inputprofiles"),
            game_settings: folder("GameSettings", "gamesettings"),
            patches: folder("Patches", "patches"),
            cheats: folder("Cheats", "cheats"),
        })
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
    }
}

const APPIMAGE_PATCHES: &str = "usr/bin/resources/patches.zip";

impl Location {
    pub fn shipped_patches(&self) -> Resource {
        let beside = |prefix: &Path| prefix.join("bin/resources/patches.zip");
        match &self.origin {
            Origin::AppImage(image) => Resource::InImage {
                image: image.clone(),
                member: APPIMAGE_PATCHES,
            },
            Origin::Flatpak(files) => Resource::File(beside(files)),
            Origin::Native(prefix) => {
                let packaged = prefix.join("share/PCSX2/resources/patches.zip");
                Resource::File(if packaged.is_file() {
                    packaged
                } else {
                    beside(prefix)
                })
            }
        }
    }
}

fn newest_in(dir: &Path, scheme: VersionScheme) -> Option<Version> {
    metainfo::newest_for_app(dir, FLATPAK_ID, scheme)
}

fn prefix_of(binary: &Path) -> Option<PathBuf> {
    binary.parent()?.parent().map(Path::to_owned)
}

fn version_of(origin: &Origin, runtime: &dyn AppImageRuntime) -> Option<Version> {
    let scheme = VersionScheme::DottedTag;
    match origin {
        Origin::AppImage(image) => {
            let extracted = appimage::extract(runtime, image, APPIMAGE_METAINFO).ok()?;
            let dir = extracted.root().join("usr/share/metainfo");
            newest_in(&dir, scheme)
        }
        Origin::Flatpak(files) => newest_in(&files.join("share/metainfo"), scheme),
        Origin::Native(prefix) => newest_in(&prefix.join("share/metainfo"), scheme),
    }
}

pub(super) fn read_build(
    path: &Path,
    runtime: &dyn AppImageRuntime,
) -> Result<Build, AdapterError> {
    let shape = build::shape(path, &[BINARY], &[FLATPAK_ID])?;
    Ok(shape.build(InstallKind::Native, |shape| {
        let origin = match shape {
            Shape::AppImage(image) => Origin::AppImage(image.clone()),
            Shape::Flatpak { files, .. } => Origin::Flatpak(files.clone()),
            Shape::Folder { prefix, .. } => Origin::Native(prefix.clone()),
        };
        version_of(&origin, runtime)
    }))
}
