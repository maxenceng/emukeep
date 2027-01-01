//! Finding RetroArch's installs and, for each, where its config is.
//!
//! RetroArch reads `retroarch.cfg` from `$XDG_CONFIG_HOME/retroarch`, else `~/.config/retroarch`,
//! and when that is not there from `~/.retroarch.cfg` (`open_default_config_file` in
//! `configuration.c`); the Flatpak has its own folder under `~/.var/app`. An AppImage with a
//! `<name>.AppImage.home` folder beside it runs with that folder as its home, so it reads
//! `<name>.AppImage.home/.config/retroarch` and nothing of the user's: the variables of the
//! user's session are not applied to it. What is under the config folder (the cores' files) is
//! [`super::folders`]'s.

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

/// RetroArch's app id: the Flatpak's, and what its metainfo file is named after.
pub(super) const FLATPAK_ID: &str = "org.libretro.RetroArch";

/// The binary, which is what a native install and an AppImage hold.
pub(super) const BINARY: &str = "retroarch";

/// The binary inside an AppImage, which holds the build's text.
const APPIMAGE_BINARY: &str = "usr/bin/retroarch";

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
    /// The `retroarch.cfg` RetroArch reads.
    pub cfg: PathBuf,
    /// RetroArch's own folder, which what `retroarch.cfg` leaves unset is under.
    pub base: PathBuf,
    /// What `~` is to this install.
    pub home: PathBuf,
    /// Where the app is deployed, for a Flatpak.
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

    /// A location whose config is `base/retroarch.cfg`, or `~/.retroarch.cfg` when that is not
    /// there and the older file is.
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

    /// The folders `text`, as this install's `retroarch.cfg`, sets.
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
        (CONFIG, self.cfg.clone())
    }

    /// The files of the install: `retroarch.cfg` is the one file it knows by name, the others
    /// being named after cores.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        BTreeMap::from([(CONFIG.to_owned(), self.cfg.clone())])
    }

    /// Where the libretro core info files the install ships are, if it ships any.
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
        )
        .or_else(|| binary::version_of(&files.join("bin").join(BINARY))),
        Origin::Native(binary) => binary::version_of(binary),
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
