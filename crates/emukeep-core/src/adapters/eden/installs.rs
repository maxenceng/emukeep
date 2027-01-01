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

pub(super) const FLATPAK_ID: &str = "dev.eden_emu.eden";

const APP_IDS: [&str; 2] = [FLATPAK_ID, "org.eden_emu.eden"];

pub(super) const BINARY: &str = "eden";

pub(super) const CONFIG: &str = super::CONFIG;

const APPIMAGE_METAINFO: &str = "usr/share/metainfo/*.xml";

const APPIMAGE_BINARIES: [&str; 2] = ["usr/bin/eden", "shared/bin/eden"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    AppImage(PathBuf),
    Flatpak(PathBuf),
    Native(PathBuf),
}

#[derive(Debug, Clone)]
pub(super) struct Location {
    pub origin: Origin,
    config_root: PathBuf,
    data_folder: PathBuf,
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
        Some(match &self.origin {
            Origin::AppImage(image) => StartCommand::program(image),
            Origin::Flatpak(_) => StartCommand::flatpak(FLATPAK_ID, self.deployment.clone()),
            Origin::Native(binary) => StartCommand::program(binary),
        })
    }

    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.config())
    }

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

    pub fn config_folder(&self) -> &Path {
        &self.config_root
    }

    pub fn config(&self) -> PathBuf {
        self.config_root.join(CONFIG)
    }

    pub fn keys(&self) -> PathBuf {
        self.data_folder.join("keys")
    }

    pub fn game_file(&self, id: &str) -> PathBuf {
        self.config_root.join("custom").join(format!("{id}.ini"))
    }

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

fn newest_in(dir: &Path) -> Option<Version> {
    APP_IDS
        .iter()
        .filter_map(|id| metainfo::newest_for_app(dir, id, VersionScheme::DottedRc))
        .max()
}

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
            let packaged = binary
                .parent()
                .and_then(Path::parent)
                .and_then(|prefix| newest_in(&prefix.join("share/metainfo")));
            packaged.or_else(|| binary::version_of(binary))
        }
    }
}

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
