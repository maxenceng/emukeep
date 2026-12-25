use std::fs;

use super::*;

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temp home"),
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().expect("a parent")).expect("dirs");
        fs::write(path, text).expect("write");
    }

    fn host(&self) -> Host {
        Host::at(self.dir.path())
    }

    fn appimage(&self) {
        self.write("Applications/Shadps4-qt.AppImage", "");
    }

    fn install(&self) -> Shadps4Install {
        Shadps4::new(self.host()).install().expect("an install")
    }

    fn config(&self) -> Result<Shadps4Config, AdapterError> {
        self.install().config()
    }
}

#[test]
fn no_appimage_and_no_flatpak_is_no_install() {
    let home = Home::new();

    assert!(matches!(
        Shadps4::new(home.host()).install(),
        Err(AdapterError::NoInstall { .. })
    ));
}

#[test]
fn an_appimage_keeps_its_user_dir_in_the_xdg_data_folder_and_a_relative_variable_is_ignored() {
    let home = Home::new();
    home.appimage();

    assert_eq!(home.install().kind, InstallKind::AppImage);
    assert_eq!(home.install().user_dir, home.path(".local/share/shadPS4"));

    let mut host = home.host();
    host.env
        .insert("XDG_DATA_HOME".into(), home.path("data").into_os_string());
    let moved = Shadps4::new(host).install().expect("an install");
    assert_eq!(moved.user_dir, home.path("data/shadPS4"));

    let mut host = home.host();
    host.env.insert("XDG_DATA_HOME".into(), "relative".into());
    let ignored = Shadps4::new(host).install().expect("an install");
    assert_eq!(ignored.user_dir, home.path(".local/share/shadPS4"));
}

#[test]
fn the_flatpak_keeps_its_user_dir_in_its_sandbox() {
    let home = Home::new();
    fs::create_dir_all(home.path(&format!(
        ".local/share/flatpak/app/{FLATPAK_ID}/current/active"
    )))
    .expect("deployment");

    let install = home.install();

    assert_eq!(install.kind, InstallKind::Flatpak);
    assert_eq!(
        install.user_dir,
        home.path(&format!(".var/app/{FLATPAK_ID}/data/shadPS4"))
    );
}

#[test]
fn the_install_that_has_a_config_is_the_one_used() {
    let home = Home::new();
    home.appimage();
    fs::create_dir_all(home.path(&format!(
        ".local/share/flatpak/app/{FLATPAK_ID}/current/active"
    )))
    .expect("deployment");
    home.write(
        &format!(".var/app/{FLATPAK_ID}/data/shadPS4/config.json"),
        "{}",
    );

    assert_eq!(home.install().kind, InstallKind::Flatpak);
}

#[test]
fn config_json_gives_the_enabled_install_dirs_in_order_and_the_addon_dir() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".local/share/shadPS4/config.json",
        r#"{"General": {"install_dirs": [
            {"enabled": false, "path": "/off"},
            {"enabled": true, "path": "/games"},
            {"enabled": true, "path": "/more"}],
          "addon_install_dir": "/dlc"}}"#,
    );

    let config = home.config().expect("a config");

    assert_eq!(
        config.enabled_install_dirs(),
        [PathBuf::from("/games"), PathBuf::from("/more")]
    );
    assert_eq!(config.addon_dir, Some(PathBuf::from("/dlc")));
}

#[test]
fn a_plain_path_in_config_json_s_list_is_an_enabled_install_dir() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".local/share/shadPS4/config.json",
        r#"{"General": {"install_dirs": ["/games"]}}"#,
    );

    assert_eq!(
        home.config().expect("a config").enabled_install_dirs(),
        [PathBuf::from("/games")]
    );
}

#[test]
fn config_toml_is_read_when_there_is_no_config_json() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".local/share/shadPS4/config.toml",
        "[General]\ninstallDirs = [\"/games\", \"/more\"]\naddonInstallDir = \"/dlc\"\n",
    );

    let config = home.config().expect("a config");

    assert_eq!(
        config.enabled_install_dirs(),
        [PathBuf::from("/games"), PathBuf::from("/more")]
    );
    assert_eq!(config.addon_dir, Some(PathBuf::from("/dlc")));
}

#[test]
fn config_toml_keys_at_the_top_and_a_parallel_enabled_list_are_read() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".local/share/shadPS4/config.toml",
        "installDirs = [\"/off\", \"/games\"]\ninstallDirsEnabled = [false, true]\n",
    );

    let config = home.config().expect("a config");

    assert_eq!(config.enabled_install_dirs(), [PathBuf::from("/games")]);
    assert_eq!(config.addon_dir, None);
}

#[test]
fn config_json_wins_over_config_toml() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".local/share/shadPS4/config.json",
        r#"{"General": {"install_dirs": [{"enabled": true, "path": "/json"}]}}"#,
    );
    home.write(
        ".local/share/shadPS4/config.toml",
        "installDirs = [\"/toml\"]\n",
    );

    assert_eq!(
        home.config().expect("a config").enabled_install_dirs(),
        [PathBuf::from("/json")]
    );
}

#[test]
fn no_config_at_all_is_a_config_that_names_nothing_and_a_broken_one_is_the_error() {
    let home = Home::new();
    home.appimage();

    let none = home.config().expect("nothing named");
    assert!(none.enabled_install_dirs().is_empty());
    assert_eq!(none.addon_dir, None);

    home.write(".local/share/shadPS4/config.json", "{ not json");
    assert!(home.config().is_err());
}

#[test]
fn an_unreadable_config_toml_is_the_error_not_an_empty_config() {
    let home = Home::new();
    home.appimage();
    home.write(".local/share/shadPS4/config.toml", "installDirs = [");

    assert!(home.config().is_err());
}

struct Running(Vec<&'static str>);

impl ProcessList for Running {
    fn process_names(&self) -> std::io::Result<Vec<String>> {
        Ok(self.0.iter().map(|name| (*name).to_owned()).collect())
    }

    fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
        Ok(self.0.iter().map(|name| (*name).to_owned()).collect())
    }

    fn executables(&self) -> std::io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
}

#[test]
fn shadps4_runs_by_its_process_name_or_its_flatpak_id() {
    let home = Home::new();
    let shadps4 = Shadps4::new(home.host());

    assert_eq!(
        shadps4.is_running(&Running(vec!["shadps4"])),
        RunState::Running
    );
    assert_eq!(
        shadps4.is_running(&Running(vec![FLATPAK_ID])),
        RunState::Running
    );
    assert_eq!(
        shadps4.is_running(&Running(vec!["firefox"])),
        RunState::NotRunning
    );
}
