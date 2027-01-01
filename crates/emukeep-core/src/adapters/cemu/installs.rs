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

pub(super) const FLATPAK_ID: &str = "info.cemu.Cemu";

pub(super) const BINARY: &str = "Cemu";

pub(super) const NATIVE_NAMES: [&str; 2] = [BINARY, "cemu"];

const APPIMAGE_BINARY: &str = "usr/bin/Cemu";

pub(super) const CONFIG: &str = "settings.xml";

pub(super) const PROFILES: &str = "controllerProfiles";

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
        (CONFIG, self.config_root.join(CONFIG))
    }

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

    pub fn game_file(&self, id: &str) -> PathBuf {
        self.config_root
            .join("gameProfiles")
            .join(format!("{id}.ini"))
    }

    pub fn game_profiles(&self) -> PathBuf {
        self.config_root.join("gameProfiles")
    }

    pub fn controller_profiles(&self) -> PathBuf {
        self.config_root.join(PROFILES)
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_root.join(CONFIG)
    }

    pub fn data_folder(&self) -> &Path {
        &self.data_folder
    }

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

fn read_shipped(path: &Path) -> Result<Option<String>, AdapterError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(path, &err)),
    }
}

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
