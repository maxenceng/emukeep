use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{CONFIG, binary};
use crate::adapters::Deployment;
use crate::adapters::build::{self, Shape};
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, Shipped, StartCommand,
    appimage, flatpak, metainfo,
};

pub(super) const FLATPAK_ID: &str = "io.github.ryubing.Ryujinx";

pub(super) const BINARY: &str = "Ryujinx";

const NATIVE_NAMES: [&str; 2] = ["Ryujinx", "ryujinx"];

const TARBALL: &str = "Applications/publish";

const APPIMAGE_BINARY: &str = "usr/lib/Ryujinx";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    Tarball(PathBuf),
    AppImage(PathBuf),
    Flatpak(PathBuf),
    Native(PathBuf),
}

#[derive(Debug, Clone)]
pub(super) struct Location {
    pub origin: Origin,
    base: PathBuf,
    config: PathBuf,
    deployment: Option<Deployment>,
}

pub(super) fn locations(host: &Host) -> Vec<Location> {
    let standard = host
        .absolute_env("XDG_CONFIG_HOME")
        .unwrap_or_else(|| host.home.join(".config"))
        .join("Ryujinx");
    let in_standard = |origin| Location {
        deployment: None,
        origin,
        config: standard.join(CONFIG),
        base: standard.clone(),
    };
    let mut found = Vec::new();
    let tarball = host.home.join(TARBALL).join(BINARY);
    if tarball.is_file() {
        found.push(Location::beside(
            Origin::Tarball(tarball.clone()),
            &tarball,
            &standard,
        ));
    }
    for image in appimage::named(&host.home.join("Applications"), "ryujinx") {
        found.push(in_standard(Origin::AppImage(image)));
    }
    let sandbox = host
        .home
        .join(".var/app")
        .join(FLATPAK_ID)
        .join("config/Ryujinx");
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            config: sandbox.join(CONFIG),
            base: sandbox.clone(),
        });
    }
    if let Some(binary) = host.find_binary(&NATIVE_NAMES) {
        let same = |other: &Path| other.canonicalize().ok() == binary.canonicalize().ok();
        if !same(&tarball) {
            found.push(Location::beside(
                Origin::Native(binary.clone()),
                &binary,
                &standard,
            ));
        }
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
    fn beside(origin: Origin, binary: &Path, standard: &Path) -> Self {
        let folder = binary
            .canonicalize()
            .ok()
            .and_then(|real| real.parent().map(Path::to_owned))
            .or_else(|| binary.parent().map(Path::to_owned))
            .unwrap_or_default();
        let portable = folder.join("portable");
        let base = if portable.is_dir() {
            portable
        } else {
            standard.to_owned()
        };
        let local = folder.join(CONFIG);
        let config = if local.is_file() {
            local
        } else {
            base.join(CONFIG)
        };
        Self {
            deployment: None,
            origin,
            base,
            config,
        }
    }

    pub fn kind(&self) -> InstallKind {
        match self.origin {
            Origin::Tarball(_) => InstallKind::Tarball,
            Origin::AppImage(_) => InstallKind::AppImage,
            Origin::Flatpak(_) => InstallKind::Flatpak,
            Origin::Native(_) => InstallKind::Native,
        }
    }

    pub fn shipped(&self) -> Shipped {
        match &self.origin {
            Origin::Tarball(binary) | Origin::Native(binary) => Shipped::Folder(
                binary
                    .canonicalize()
                    .ok()
                    .and_then(|real| real.parent().map(Path::to_owned))
                    .or_else(|| binary.parent().map(Path::to_owned))
                    .unwrap_or_default(),
            ),
            Origin::AppImage(_) => Shipped::Nothing,
            Origin::Flatpak(files) => Shipped::Flatpak {
                app_id: FLATPAK_ID.to_owned(),
                files: files.clone(),
            },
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
            Origin::Tarball(binary) | Origin::Native(binary) => StartCommand::program(binary),
            Origin::AppImage(image) => StartCommand::program(image),
            Origin::Flatpak(_) => StartCommand::flatpak(FLATPAK_ID, self.deployment.clone()),
        })
    }

    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.config.clone())
    }

    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        BTreeMap::from([(CONFIG.to_owned(), self.config.clone())])
    }

    pub fn game_file(&self, id: &str) -> PathBuf {
        self.games().join(id).join(CONFIG)
    }

    pub fn games(&self) -> PathBuf {
        self.base.join("games")
    }

    pub fn profiles(&self) -> PathBuf {
        self.base.join("profiles")
    }

    pub fn mods_json(&self, id: &str) -> PathBuf {
        self.games().join(id).join("mods.json")
    }

    pub fn mods(&self) -> PathBuf {
        self.base.join("mods")
    }

    pub fn game_mods(&self, id: &str) -> Result<PathBuf, AdapterError> {
        let contents = self.mods().join("contents");
        let entries = match std::fs::read_dir(&contents) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(contents.join(id));
            }
            Err(err) => {
                return Err(AdapterError::Io {
                    path: contents,
                    message: err.to_string(),
                });
            }
        };
        let mut named: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(std::ffi::OsStr::to_str)
                    .is_some_and(|name| name.eq_ignore_ascii_case(id))
                    && path.is_dir()
            })
            .collect();
        named.sort();
        Ok(named
            .into_iter()
            .next()
            .unwrap_or_else(|| contents.join(id)))
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
    }
}

fn version_of(origin: &Origin, runtime: &dyn AppImageRuntime) -> Option<Version> {
    match origin {
        Origin::Tarball(binary) | Origin::Native(binary) => binary::version_of(binary),
        Origin::AppImage(image) => {
            let extracted = appimage::extract(runtime, image, APPIMAGE_BINARY).ok()?;
            binary::version_of(&extracted.root().join(APPIMAGE_BINARY))
        }
        Origin::Flatpak(files) => metainfo::newest_for_app(
            &files.join("share/metainfo"),
            FLATPAK_ID,
            VersionScheme::Dotted,
        ),
    }
}

pub(super) fn read_build(
    path: &Path,
    runtime: &dyn AppImageRuntime,
) -> Result<Build, AdapterError> {
    let shape = build::shape(path, &NATIVE_NAMES, &[FLATPAK_ID])?;
    Ok(shape.build(InstallKind::Tarball, |shape| {
        let origin = match shape {
            Shape::AppImage(image) => Origin::AppImage(image.clone()),
            Shape::Flatpak { files, .. } => Origin::Flatpak(files.clone()),
            Shape::Folder { executable, .. } => Origin::Tarball(executable.clone()),
        };
        version_of(&origin, runtime)
    }))
}
