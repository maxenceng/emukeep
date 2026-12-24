//! Where RetroArch keeps its overrides, options, remaps and cheats, read from `retroarch.cfg`.
//!
//! `rgui_config_directory` holds the files named after a core, `input_remapping_directory` the
//! remaps and `cheat_database_path` the cheats. When `retroarch.cfg` does not set one RetroArch
//! uses a folder under its own (`platform_unix.c`, `config_set_defaults` in `configuration.c`):
//! `config`, `config/remaps` and `cheats`. A config folder that is set but empty, or `default`,
//! is the folder `retroarch.cfg` is in (`configuration.c`, `fill_pathname_application_special`),
//! and an empty remaps or cheats folder means RetroArch loads none. A path starts with `~` for
//! the home (`fill_pathname_expand_special`); one that starts with `:` is relative to the
//! application, which is not somewhere emukeep can tell, and one that is relative otherwise is
//! read against RetroArch's working directory: both are refused.

use std::path::{Path, PathBuf};

use super::kv;
use super::names::Kind;

const CONFIG_FOLDER: &str = "rgui_config_directory";
const REMAPS_FOLDER: &str = "input_remapping_directory";
const CHEATS_FOLDER: &str = "cheat_database_path";

/// The folders RetroArch reads its per-core files from, as `retroarch.cfg` sets them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Folders {
    config: Folder,
    remaps: Folder,
    cheats: Folder,
    /// Where core info files are: the setting when it names a folder, and RetroArch's own.
    info: Vec<PathBuf>,
}

/// A folder `retroarch.cfg` names: where it is, or why emukeep cannot say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Folder {
    At(PathBuf),
    /// RetroArch reads nothing from it: the setting is empty.
    None(String),
    Unresolvable(String),
}

impl Folders {
    /// The folders `text`, the `retroarch.cfg` at `cfg`, sets. `base` is RetroArch's own folder,
    /// which the defaults are under, and `home` is what `~` is.
    pub fn read(cfg: &Path, text: &str, base: &Path, home: &Path) -> Self {
        let held = kv::pairs(text);
        let folder = |name: &str, default: PathBuf, empty: Folder| match held.get(name) {
            None => Folder::At(default),
            Some(value) if value.is_empty() => empty,
            Some(value) => resolve(name, value, home),
        };
        let in_cfg_folder = cfg.parent().unwrap_or(cfg).to_owned();
        let config = match held.get(CONFIG_FOLDER) {
            None => Folder::At(base.join("config")),
            Some(value) if value.is_empty() || value == "default" => {
                Folder::At(in_cfg_folder.clone())
            }
            Some(value) => resolve(CONFIG_FOLDER, value, home),
        };
        let mut info = Vec::new();
        if let Some(value) = held.get("libretro_info_path")
            && !value.is_empty()
            && value != "default"
            && let Folder::At(path) = resolve("libretro_info_path", value, home)
        {
            info.push(path);
        }
        info.push(base.join("cores"));
        Self {
            info,
            config,
            remaps: folder(
                REMAPS_FOLDER,
                base.join("config/remaps"),
                Folder::None(
                    "input_remapping_directory is empty, so RetroArch loads no remaps".to_owned(),
                ),
            ),
            cheats: folder(
                CHEATS_FOLDER,
                base.join("cheats"),
                Folder::None(
                    "cheat_database_path is empty, so RetroArch loads no cheats".to_owned(),
                ),
            ),
        }
    }

    /// The setting that puts files named after a core somewhere else in `other`, if one does.
    pub fn moved(&self, other: &Self) -> Option<&'static str> {
        [
            (CONFIG_FOLDER, &self.config, &other.config),
            (REMAPS_FOLDER, &self.remaps, &other.remaps),
            (CHEATS_FOLDER, &self.cheats, &other.cheats),
        ]
        .into_iter()
        .find_map(|(setting, here, there)| (here != there).then_some(setting))
    }

    /// The folder of the files named after a core: overrides, options, and shader presets.
    pub fn config(&self) -> Result<&Path, String> {
        self.config.path()
    }

    /// The folders core info files may be in.
    pub fn info(&self) -> &[PathBuf] {
        &self.info
    }

    /// The folder cheats are placed under.
    pub fn cheats(&self) -> Result<&Path, String> {
        self.cheats.path()
    }

    /// The folder of the core `core`'s files of `kind`: remaps are in the remaps folder, the rest
    /// in the config folder.
    pub fn of(&self, core: &str, kind: Kind) -> Result<PathBuf, String> {
        let folder = match kind {
            Kind::Rmp => &self.remaps,
            Kind::Cfg | Kind::Opt => &self.config,
        };
        Ok(folder.path()?.join(core))
    }
}

impl Folder {
    pub(super) fn path(&self) -> Result<&Path, String> {
        match self {
            Self::At(path) => Ok(path),
            Self::None(why) | Self::Unresolvable(why) => Err(why.to_string()),
        }
    }
}

pub(super) fn resolve(setting: &str, value: &str, home: &Path) -> Folder {
    let path = if value == "~" {
        home.to_owned()
    } else if let Some(rest) = value.strip_prefix("~/") {
        home.join(rest)
    } else if value.starts_with(':') {
        return Folder::Unresolvable(format!(
            "{setting} is `{value}`, which is relative to RetroArch's own folder: set an absolute path"
        ));
    } else {
        PathBuf::from(value)
    };
    if path.is_absolute() {
        Folder::At(path)
    } else {
        Folder::Unresolvable(format!(
            "{setting} is `{value}`, which RetroArch reads against its working directory: set an absolute path"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Folders {
        Folders::read(
            Path::new("/c/retroarch/retroarch.cfg"),
            text,
            Path::new("/c/retroarch"),
            Path::new("/h"),
        )
    }

    #[test]
    fn without_the_settings_the_folders_are_under_retroarchs_own() {
        let folders = read("video_driver = \"vulkan\"\n");
        assert_eq!(folders.config(), Ok(Path::new("/c/retroarch/config")));
        assert_eq!(
            folders.of("Flycast", Kind::Rmp),
            Ok(PathBuf::from("/c/retroarch/config/remaps/Flycast"))
        );
        assert_eq!(folders.cheats(), Ok(Path::new("/c/retroarch/cheats")));
    }

    #[test]
    fn the_settings_are_followed_and_a_tilde_is_the_home() {
        let folders = read(
            "rgui_config_directory = \"/x/cfg\"\ninput_remapping_directory = \"~/remaps\"\ncheat_database_path = \"/x/cheats\"\n",
        );
        assert_eq!(
            folders.of("Flycast", Kind::Opt),
            Ok(PathBuf::from("/x/cfg/Flycast"))
        );
        assert_eq!(
            folders.of("Flycast", Kind::Rmp),
            Ok(PathBuf::from("/h/remaps/Flycast"))
        );
        assert_eq!(folders.cheats(), Ok(Path::new("/x/cheats")));
    }

    #[test]
    fn an_empty_or_default_config_folder_is_the_folder_of_retroarch_cfg() {
        for value in ["", "default"] {
            let folders = read(&format!("rgui_config_directory = \"{value}\"\n"));
            assert_eq!(folders.config(), Ok(Path::new("/c/retroarch")), "{value:?}");
        }
    }

    #[test]
    fn an_empty_remaps_or_cheats_folder_means_none_is_read() {
        let folders = read("input_remapping_directory = \"\"\ncheat_database_path = \"\"\n");
        assert!(
            folders
                .of("Flycast", Kind::Rmp)
                .expect_err("none")
                .contains("no remaps")
        );
        assert!(folders.cheats().expect_err("none").contains("no cheats"));
        assert!(folders.of("Flycast", Kind::Opt).is_ok());
    }

    #[test]
    fn a_path_relative_to_the_application_or_the_working_directory_is_refused_when_used() {
        let folders =
            read("rgui_config_directory = \":/config\"\ncheat_database_path = \"cheats\"\n");
        assert!(folders.config().expect_err("refused").contains(":/config"));
        assert!(
            folders
                .cheats()
                .expect_err("refused")
                .contains("working directory")
        );
    }
}
