use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::binary;
use super::folders::Folders;
use super::names::CONFIG;
use crate::adapters::Deployment;
use crate::adapters::build::{self, Shape};
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Build, Host, Install, InstallKind, Shipped, StartCommand,
    appimage, flatpak, metainfo,
};

pub(super) const FLATPAK_ID: &str = "org.libretro.RetroArch";

pub(super) const BINARY: &str = "retroarch";

const APPIMAGE_BINARY: &str = "usr/bin/retroarch";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    AppImage(PathBuf),
    Flatpak(PathBuf),
    Native(PathBuf),
}

#[derive(Debug, Clone)]
pub(super) struct Location {
    pub origin: Origin,
    pub cfg: PathBuf,
    pub base: PathBuf,
    pub home: PathBuf,
    deployment: Option<Deployment>,
}

pub(super) fn locations(host: &Host) -> Vec<Location> {
    let standard = |origin| {
        let base = host
            .absolute_env("XDG_CONFIG_HOME")
            .unwrap_or_else(|| host.home.join(".config"))
            .join("retroarch");
        Location::with_legacy(origin, base, &host.home)
    };
    let mut found: Vec<Location> = Vec::new();
    for image in appimage::named(&host.home.join("Applications"), BINARY) {
        let mut portable = OsString::from(image.as_os_str());
        portable.push(".home");
        let portable = PathBuf::from(portable);
        found.push(if portable.is_dir() {
            let base = portable.join(".config/retroarch");
            Location::with_legacy(Origin::AppImage(image), base, &portable)
        } else {
            standard(Origin::AppImage(image))
        });
    }
    let sandbox = host
        .home
        .join(".var/app")
        .join(FLATPAK_ID)
        .join("config/retroarch");
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.path.join("files")),
            deployment: Some(active.deployment),
            cfg: sandbox.join(CONFIG),
            base: sandbox.clone(),
            home: host.home.clone(),
        });
    }
    if let Some(binary) = host.find_binary(&[BINARY]) {
        found.push(standard(Origin::Native(binary)));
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

    fn with_legacy(origin: Origin, base: PathBuf, home: &Path) -> Self {
        let current = base.join(CONFIG);
        let legacy = home.join(".retroarch.cfg");
        let cfg = if !current.exists() && legacy.is_file() {
            legacy
        } else {
            current
        };
        Self {
            deployment: None,
            origin,
            cfg,
            base,
            home: home.to_owned(),
        }
    }

    pub fn folders(&self, text: &str) -> Folders {
        Folders::read(&self.cfg, text, &self.base, &self.home)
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
        (CONFIG, self.cfg.clone())
    }

    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        BTreeMap::from([(CONFIG.to_owned(), self.cfg.clone())])
    }

    pub fn shipped_info(&self) -> Option<PathBuf> {
        match &self.origin {
            Origin::Flatpak(files) => Some(files.join("share/libretro/info")),
            Origin::Native(binary) => binary
                .canonicalize()
                .ok()?
                .parent()
                .and_then(Path::parent)
                .map(|prefix| prefix.join("share/libretro/info")),
            Origin::AppImage(_) => None,
        }
    }

    fn version(&self, runtime: &dyn AppImageRuntime) -> Option<Version> {
        version_of(&self.origin, runtime)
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
        )
        .or_else(|| binary::version_of(&files.join("bin").join(BINARY))),
        Origin::Native(binary) => binary::version_of(binary),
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
            Shape::Folder { executable, .. } => Origin::Native(executable.clone()),
        };
        version_of(&origin, runtime)
    }))
}
