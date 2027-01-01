//! Finding Dolphin's installs and, for each, where its files are.
//!
//! A native Dolphin resolves its user dir the way Dolphin does (`UICommon::SetUserDirectory`):
//! `$DOLPHIN_EMU_USERPATH`, else `~/.dolphin-emu` when it exists, else the XDG config and data
//! dirs. The Flatpak is always the XDG form, inside its own `~/.var/app/<id>`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters::appimage::AppImageRuntime;
use crate::adapters::build::{self, Shape};
use crate::adapters::locate::Located;
use crate::adapters::version::{Version, VersionScheme};
use crate::adapters::{AdapterError, Build, Host, Install, InstallKind, Shipped, StartCommand};
use crate::adapters::{flatpak, metainfo};

pub(super) const FLATPAK_ID: &str = "org.DolphinEmu.dolphin-emu";
const METAINFO: &str = "share/metainfo/org.DolphinEmu.dolphin-emu.metainfo.xml";

/// The binaries that mean Dolphin is installed natively.
const BINARIES: [&str; 2] = ["dolphin-emu", "dolphin-emu-nogui"];

/// The configs Dolphin keeps in its config dir, which are logical files of the same name.
const CONFIGS: [&str; 5] = [
    "Dolphin.ini",
    "GFX.ini",
    "GCPadNew.ini",
    "WiimoteNew.ini",
    "Hotkeys.ini",
];

/// An install, and the directories of Dolphin's own that the [`Install`] does not name.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub install: Install,
    /// The user's `GameSettings` dir, where their per-game files are.
    pub game_settings: PathBuf,
    /// The `GameSettings` Dolphin ships, when the install has them.
    pub sys_game_settings: Option<PathBuf>,
    /// What the install ships that SDL can be loaded from: a Flatpak's `/app`; a native install's
    /// libraries are the system's.
    pub sdl: Shipped,
}

impl Located for Found {
    fn kind(&self) -> InstallKind {
        self.install.kind
    }

    fn settings(&self) -> (&'static str, PathBuf) {
        let [name, ..] = CONFIGS;
        let path = self.install.files.get(name).cloned().unwrap_or_default();
        (name, path)
    }

    fn install(&self, _runtime: &dyn AppImageRuntime) -> Install {
        self.install.clone()
    }
}

/// Where Dolphin keeps what the user changed. Both may not exist yet, when Dolphin never ran.
struct UserDirs {
    /// `Dolphin.ini`, `GFX.ini`, the pad configs and `Profiles/`.
    config: PathBuf,
    /// The user's `GameSettings`.
    games: PathBuf,
}

pub(super) fn detect(host: &Host) -> Vec<Found> {
    let mut found = Vec::new();
    for flat in flatpak::active_deployments(host, FLATPAK_ID) {
        let active = &flat.path;
        let version = read_version(&active.join("files").join(METAINFO));
        let user = host.home.join(".var/app").join(FLATPAK_ID);
        let dirs = UserDirs {
            config: user.join("config/dolphin-emu"),
            games: user.join("data/dolphin-emu/GameSettings"),
        };
        let shipped = shipped_games(&active.join("files"));
        let mut one = found_at(
            (
                InstallKind::Flatpak,
                Some(StartCommand::flatpak(FLATPAK_ID, Some(flat.deployment))),
            ),
            version,
            &dirs,
            shipped,
        );
        one.sdl = Shipped::Flatpak {
            app_id: FLATPAK_ID.to_owned(),
            files: active.join("files"),
        };
        found.push(one);
    }
    if let Some(binary) = host.find_binary(&BINARIES)
        && let Some(prefix) = binary.parent().and_then(Path::parent).map(Path::to_owned)
    {
        let version = read_version(&prefix.join(METAINFO));
        let shipped = shipped_games(&prefix);
        found.push(found_at(
            (InstallKind::Native, Some(StartCommand::program(binary))),
            version,
            &native_dirs(host),
            shipped,
        ));
    }
    found
}

fn found_at(
    (kind, start): (InstallKind, Option<StartCommand>),
    version: Option<Version>,
    dirs: &UserDirs,
    sys_game_settings: Option<PathBuf>,
) -> Found {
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
            start,
        },
        game_settings: dirs.games.clone(),
        sys_game_settings,
        sdl: Shipped::Nothing,
    }
}

/// Dolphin's shipped `GameSettings` under `prefix` (`share/dolphin-emu/Sys` in the Flatpak,
/// `share/dolphin-emu/sys` in a distribution's package).
fn shipped_games(prefix: &Path) -> Option<PathBuf> {
    ["Sys", "sys"]
        .iter()
        .map(|sys| {
            prefix
                .join("share/dolphin-emu")
                .join(sys)
                .join("GameSettings")
        })
        .find(|dir| dir.is_dir())
}

fn native_dirs(host: &Host) -> UserDirs {
    let legacy = host.home.join(".dolphin-emu");
    if let Some(user) = host.path_env("DOLPHIN_EMU_USERPATH") {
        return UserDirs {
            config: user.join("Config"),
            games: user.join("GameSettings"),
        };
    }
    if legacy.exists() {
        return UserDirs {
            config: legacy.join("Config"),
            games: legacy.join("GameSettings"),
        };
    }
    let xdg = |name: &str, fallback: &str| {
        host.absolute_env(name)
            .unwrap_or_else(|| host.home.join(fallback))
            .join("dolphin-emu")
    };
    UserDirs {
        config: xdg("XDG_CONFIG_HOME", ".config"),
        games: xdg("XDG_DATA_HOME", ".local/share").join("GameSettings"),
    }
}

fn read_version(path: &Path) -> Option<Version> {
    metainfo::read(path, VersionScheme::YearMonth)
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

/// The build at `path`: a Flatpak app folder, or an unpacked prefix holding `bin/dolphin-emu`.
/// Dolphin publishes no AppImage, so one is refused.
pub(super) fn read_build(path: &Path) -> Result<Build, AdapterError> {
    let shape = build::shape(path, &BINARIES, &[FLATPAK_ID])?;
    if matches!(shape, Shape::AppImage(_)) {
        return Err(AdapterError::Io {
            path: path.to_owned(),
            message: "is an AppImage, which Dolphin does not publish: give a Flatpak app folder or an unpacked prefix".to_owned(),
        });
    }
    Ok(shape.build(InstallKind::Native, |shape| match shape {
        Shape::Flatpak { files, .. } => read_version(&files.join(METAINFO)),
        Shape::Folder { prefix, .. } => read_version(&prefix.join(METAINFO)),
        Shape::AppImage(_) => None,
    }))
}
