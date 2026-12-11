//! Finding PCSX2's installs and, for each, where its files are.
//!
//! PCSX2 keeps its data in a data root: `$XDG_CONFIG_HOME/PCSX2` when that variable is absolute,
//! else `~/.config/PCSX2` (`EmuFolders::SetDataDirectory`); the Flatpak has its own under
//! `~/.var/app`. `PCSX2.ini` is in `inis` of the data root, and the folders for game settings,
//! patches, cheats and input profiles are in the data root unless `PCSX2.ini [Folders]` moves
//! them. Portable mode and an AppImage's own `.config` folder are not followed.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::ini;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{
    AdapterError, AppImageRuntime, Host, Install, InstallKind, appimage, flatpak, metainfo,
};

/// PCSX2's app id: the Flatpak's, and what its metainfo file is named after in every install.
pub(super) const FLATPAK_ID: &str = "net.pcsx2.PCSX2";

/// The binary of the Qt build, which is what a native install and an AppImage hold.
pub(super) const BINARY: &str = "pcsx2-qt";

/// The logical file of the main config.
pub(super) const CONFIG: &str = "PCSX2.ini";

/// The metainfo of an AppImage, and the pattern that unpacks it.
const APPIMAGE_METAINFO: &str = "usr/share/metainfo/*.xml";

/// Where an install is, which says where its metainfo and the patches it ships are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Origin {
    AppImage(PathBuf),
    /// The `files` dir of the app's active deployment: its `/app`.
    Flatpak(PathBuf),
    /// The directory the binary is installed under (`/usr` for `/usr/bin/pcsx2-qt`).
    Native(PathBuf),
}

/// An install as far as it can be told without reading its version, which for an AppImage means
/// running it.
#[derive(Debug, Clone)]
pub(super) struct Location {
    pub origin: Origin,
    data_root: PathBuf,
}

/// The folders PCSX2 reads per-game content from, where `PCSX2.ini [Folders]` has moved them or
/// not.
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
    for image in appimages(&host.home.join("Applications")) {
        found.push(Location {
            origin: Origin::AppImage(image),
            data_root: xdg_root.clone(),
        });
    }
    for active in flatpak::active_deployments(host, FLATPAK_ID) {
        found.push(Location {
            origin: Origin::Flatpak(active.join("files")),
            data_root: host
                .home
                .join(".var/app")
                .join(FLATPAK_ID)
                .join("config/PCSX2"),
        });
    }
    if let Some(prefix) = native_prefix(host) {
        found.push(Location {
            origin: Origin::Native(prefix),
            data_root: xdg_root,
        });
    }
    found
}

impl Location {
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
        }
    }

    /// The install as far as the files go, which is what tells one location's install from
    /// another's without reading versions. Where the input profiles are is not known when
    /// `PCSX2.ini` cannot be read, so none is listed then.
    pub fn files(&self) -> BTreeMap<String, PathBuf> {
        let mut files = BTreeMap::new();
        files.insert(CONFIG.to_owned(), self.data_root.join("inis").join(CONFIG));
        let profiles = self
            .folders()
            .map(|folders| ini_files(&folders.input_profiles))
            .unwrap_or_default();
        for path in profiles {
            if let Some(name) = path.file_name().and_then(OsStr::to_str) {
                files.insert(format!("inputprofiles/{name}"), path.clone());
            }
        }
        files
    }

    /// The folders, as `PCSX2.ini` has them. A key or a file that is not there means PCSX2's
    /// default folder, and so does an empty value. A file that is there and cannot be read is an
    /// error: guessing the default would put a game's files where PCSX2 does not look.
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
            // Read as text and not through the codec, which would take a folder called `2024.10`
            // for a number.
            let moved = ini::values(&config, "Folders", key)
                .next()
                .filter(|path| !path.is_empty());
            // As PCSX2 resolves it: an absolute path stays, any other is under the data root.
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
        let scheme = VersionScheme::DottedTag;
        match &self.origin {
            Origin::AppImage(image) => {
                let extracted = appimage::extract(runtime, image, APPIMAGE_METAINFO).ok()?;
                let dir = extracted.root().join("usr/share/metainfo");
                newest_in(&dir, scheme)
            }
            Origin::Flatpak(files) => newest_in(&files.join("share/metainfo"), scheme),
            Origin::Native(prefix) => newest_in(&prefix.join("share/metainfo"), scheme),
        }
    }
}

/// Where the patches PCSX2 ships are: a file, or a file inside an AppImage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ShippedZip {
    File(PathBuf),
    InImage {
        image: PathBuf,
        member: &'static str,
    },
}

/// `resources/patches.zip` of an AppImage, where PCSX2 keeps its resources beside its binary.
const APPIMAGE_PATCHES: &str = "usr/bin/resources/patches.zip";

impl Location {
    /// Where the install keeps `patches.zip`. A Flatpak and an AppImage keep the resources beside
    /// the binary (`bin/resources`), and a distribution's package under `share/PCSX2`
    /// (`PCSX2_APP_DATADIR`), the first of the two that has the file.
    pub fn shipped_patches(&self) -> ShippedZip {
        let beside = |prefix: &Path| prefix.join("bin/resources/patches.zip");
        match &self.origin {
            Origin::AppImage(image) => ShippedZip::InImage {
                image: image.clone(),
                member: APPIMAGE_PATCHES,
            },
            Origin::Flatpak(files) => ShippedZip::File(beside(files)),
            Origin::Native(prefix) => {
                let packaged = prefix.join("share/PCSX2/resources/patches.zip");
                ShippedZip::File(if packaged.is_file() {
                    packaged
                } else {
                    beside(prefix)
                })
            }
        }
    }
}

/// The `.ini` files in `dir`, in name order; none when it is not there.
fn ini_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension() == Some(OsStr::new("ini")))
        .collect();
    files.sort();
    files
}

/// The newest release PCSX2's metainfo in `dir` lists. A metainfo file is named after its app's
/// id, and a native install shares the folder with every other app's.
fn newest_in(dir: &Path, scheme: VersionScheme) -> Option<Version> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .and_then(|name| name.strip_prefix(FLATPAK_ID))
                .is_some_and(|rest| matches!(rest, ".metainfo.xml" | ".appdata.xml"))
        })
        .filter_map(|path| metainfo::read(&path, scheme))
        .max()
}

/// The AppImages of PCSX2 in `dir`: files called `pcsx2*.AppImage`, in any case, in name order.
fn appimages(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut images: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .map(str::to_ascii_lowercase)
                .is_some_and(|name| name.starts_with("pcsx2") && name.ends_with(".appimage"))
        })
        .collect();
    images.sort();
    images
}

/// The directory a native PCSX2 is installed under, found from the first directory of `PATH`
/// that holds its binary.
fn native_prefix(host: &Host) -> Option<PathBuf> {
    host.path
        .iter()
        .find(|dir| dir.join(BINARY).is_file())
        .and_then(|dir| dir.parent())
        .map(Path::to_owned)
}
