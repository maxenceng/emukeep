//! Finding Ryubing's installs and, for each, where its files are.
//!
//! Ryubing's base folder is `Ryujinx` under .NET's `ApplicationData`, which is `$XDG_CONFIG_HOME`
//! when that is absolute and `~/.config` otherwise (`AppDataManager.Initialize`); a `portable`
//! folder beside the executable replaces it. The global config is `Config.json` beside the
//! executable when that file is there, else the base folder's (`Program.ReloadConfig`). A game's
//! is `games/<title id>/Config.json` of the base folder, which EmuDeck makes a link into its
//! storage, and its mods are under `mods/contents/<title id>`. The Flatpak has its own folder
//! under `~/.var/app`: Flatpak sets `XDG_CONFIG_HOME` to it, which is not read from the app's
//! wrapper, and a read-only `/app` holds neither a `portable` folder nor a config.
//!
//! The installs are the tarball EmuDeck unpacks to `~/Applications/publish`, an AppImage in
//! `~/Applications`, the Flatpak and a binary on `PATH`. `--root-data-dir` is not followed.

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

/// Ryubing's app id: the Flatpak's, and what its metainfo file is named after.
pub(super) const FLATPAK_ID: &str = "io.github.ryubing.Ryujinx";

/// The executable, which is what a tarball, an AppImage and a native install hold.
pub(super) const BINARY: &str = "Ryujinx";

/// The names a native install has on `PATH`: the build's own and the one packages give it.
const NATIVE_NAMES: [&str; 2] = ["Ryujinx", "ryujinx"];

/// Where EmuDeck unpacks the tarball, under the home.
const TARBALL: &str = "Applications/publish";

/// The executable inside an AppImage (`build-appimage.sh` copies the build to `usr/lib`).
const APPIMAGE_BINARY: &str = "usr/lib/Ryujinx";

/// Where an install is, which says where its version is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    Tarball(PathBuf),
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
    /// The base folder Ryubing keeps `games`, `mods` and `profiles` in.
    base: PathBuf,
    /// The `Config.json` Ryubing reads.
    config: PathBuf,
    /// Where the app is deployed, for a Flatpak.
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
        // The tarball's folder may be on `PATH` too: one install is not two.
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
    /// An install whose executable is `binary`: what lies beside it, where the link leads, makes
    /// the base folder (`portable`) and the config (`Config.json`) its own.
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

    /// What the install ships that SDL can be loaded from: the folder its executable is in, where
    /// the build keeps `libSDL3.so`, or a Flatpak's `/app`. An AppImage is not unpacked.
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

    /// The install, with its version read: for an AppImage that runs its own runtime.
    pub fn install(&self, runtime: &dyn AppImageRuntime) -> Install {
        Install {
            kind: self.kind(),
            version: self.version(runtime),
            files: self.files(),
            start: self.start(),
        }
    }

    /// How the install is started: the tarball's executable, the AppImage itself, `flatpak run`,
    /// or the binary on `PATH`.
    pub fn start(&self) -> Option<StartCommand> {
        Some(match &self.origin {
            Origin::Tarball(binary) | Origin::Native(binary) => StartCommand::program(binary),
            Origin::AppImage(image) => StartCommand::program(image),
            Origin::Flatpak(_) => StartCommand::flatpak(FLATPAK_ID, self.deployment.clone()),
        })
    }

    /// The settings file every install has, by its logical name.
    pub fn settings(&self) -> (&'static str, PathBuf) {
        (CONFIG, self.config.clone())
    }

    /// The files of the install.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        BTreeMap::from([(CONFIG.to_owned(), self.config.clone())])
    }

    /// Where Ryubing reads a game's own settings from: `games/<title id>/Config.json`.
    pub fn game_file(&self, id: &str) -> PathBuf {
        self.games().join(id).join(CONFIG)
    }

    /// The folder with a folder per game that has its own settings.
    pub fn games(&self) -> PathBuf {
        self.base.join("games")
    }

    /// The folder of saved profiles: `controller/*.json` and `keyboard/*.json`.
    pub fn profiles(&self) -> PathBuf {
        self.base.join("profiles")
    }

    /// The game's `mods.json`, which turns its mods off.
    pub fn mods_json(&self, id: &str) -> PathBuf {
        self.games().join(id).join("mods.json")
    }

    /// The folder every mod is under, which a placement stages its copy in.
    pub fn mods(&self) -> PathBuf {
        self.base.join("mods")
    }

    /// The folder of the game's mods: an existing `mods/contents/<title id>` whatever its case
    /// (`ModLoader` finds it without case), else the id in lower case.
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

/// The version of what `origin` is: the same for an install of the user's and a build to probe.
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

/// The build at `path`: an AppImage, a Flatpak app folder, or an unpacked folder holding the
/// executable, with its version read as an install's is.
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
