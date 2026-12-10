//! Finding Dolphin's installs and, for each, where its files are.
//!
//! A native Dolphin resolves its user dir the way Dolphin does (`UICommon::SetUserDirectory`):
//! `$DOLPHIN_EMU_USERPATH`, else `~/.dolphin-emu` when it exists, else the XDG config and data
//! dirs. The Flatpak is always the XDG form, inside its own `~/.var/app/<id>`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::release;
use crate::adapters::version::Version;
use crate::adapters::{Host, Install, InstallKind};

pub(super) const FLATPAK_ID: &str = "org.DolphinEmu.dolphin-emu";
const METAINFO: &str = "share/metainfo/org.DolphinEmu.dolphin-emu.metainfo.xml";

/// The binaries that mean Dolphin is installed natively.
const BINARIES: [&str; 2] = ["dolphin-emu", "dolphin-emu-nogui"];

/// The configs Dolphin keeps in its config dir, which are logical files of the same name.
const CONFIGS: [&str; 4] = ["Dolphin.ini", "GFX.ini", "GCPadNew.ini", "WiimoteNew.ini"];

/// An install, and the directories of Dolphin's own that the [`Install`] does not name.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub install: Install,
}

/// Where Dolphin keeps what the user changed. Both may not exist yet, when Dolphin never ran.
struct UserDirs {
    /// `Dolphin.ini`, `GFX.ini`, the pad configs and `Profiles/`.
    config: PathBuf,
}

pub(super) fn detect(host: &Host) -> Vec<Found> {
    let mut found = Vec::new();
    for root in flatpak_roots(host) {
        let active = root.join("app").join(FLATPAK_ID).join("current/active");
        if active.is_dir() {
            let version = read_version(&active.join("files").join(METAINFO));
            let user = host.home.join(".var/app").join(FLATPAK_ID);
            let dirs = UserDirs {
                config: user.join("config/dolphin-emu"),
            };
            found.push(found_at(InstallKind::Flatpak, version, &dirs));
        }
    }
    if let Some(prefix) = native_prefix(host) {
        let version = read_version(&prefix.join(METAINFO));
        found.push(found_at(InstallKind::Native, version, &native_dirs(host)));
    }
    found
}

fn found_at(kind: InstallKind, version: Option<Version>, dirs: &UserDirs) -> Found {
    let mut files: BTreeMap<String, PathBuf> = CONFIGS
        .iter()
        .map(|name| ((*name).to_owned(), dirs.config.join(name)))
        .collect();
    for kind in ["GCPad", "Wiimote"] {
        files.extend(profiles(&dirs.config, kind));
    }
    Found {
        install: Install {
            kind,
            version,
            files,
        },
    }
}

/// Where Flatpak keeps installations: the user's, then the system's.
fn flatpak_roots(host: &Host) -> Vec<PathBuf> {
    let data = host
        .absolute_env("XDG_DATA_HOME")
        .unwrap_or_else(|| host.home.join(".local/share"));
    let mut roots = vec![data.join("flatpak")];
    roots.extend(host.flatpak_system.clone());
    roots
}

/// The directory a native Dolphin is installed under (`/usr` for `/usr/bin/dolphin-emu`), found
/// from the first directory of `PATH` that holds one of its binaries.
fn native_prefix(host: &Host) -> Option<PathBuf> {
    host.path
        .iter()
        .find(|dir| BINARIES.iter().any(|binary| dir.join(binary).is_file()))
        .and_then(|dir| dir.parent())
        .map(Path::to_owned)
}

fn native_dirs(host: &Host) -> UserDirs {
    let legacy = host.home.join(".dolphin-emu");
    if let Some(user) = host.path_env("DOLPHIN_EMU_USERPATH") {
        return UserDirs {
            config: user.join("Config"),
        };
    }
    if legacy.exists() {
        return UserDirs {
            config: legacy.join("Config"),
        };
    }
    let xdg = |name: &str, fallback: &str| {
        host.absolute_env(name)
            .unwrap_or_else(|| host.home.join(fallback))
            .join("dolphin-emu")
    };
    UserDirs {
        config: xdg("XDG_CONFIG_HOME", ".config"),
    }
}

fn read_version(metainfo: &Path) -> Option<Version> {
    release::newest(&fs::read_to_string(metainfo).ok()?)
}

/// The controller profiles of `kind` (`GCPad` or `Wiimote`) that exist, as logical files
/// `Config/Profiles/<kind>/<name>.ini`. Dolphin keeps them under `Profiles/` of its config dir.
fn profiles(config: &Path, kind: &str) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(config.join("Profiles").join(kind)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "ini"))
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_owned();
            Some((format!("Config/Profiles/{kind}/{name}"), path))
        })
        .collect()
}
