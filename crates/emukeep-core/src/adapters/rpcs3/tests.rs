use std::fs;

use super::*;
use crate::adapters::version::VersionScheme;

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
        self.write("Applications/rpcs3-v0.0.42.AppImage", "");
    }

    fn flatpak(&self) {
        fs::create_dir_all(self.path(&format!(
            ".local/share/flatpak/app/{FLATPAK_ID}/current/active"
        )))
        .expect("deployment");
    }

    fn install(&self) -> Rpcs3Install {
        Rpcs3::new(self.host()).install().expect("an install")
    }
}

#[test]
fn no_appimage_and_no_flatpak_is_no_install() {
    let home = Home::new();

    assert!(matches!(
        Rpcs3::new(home.host()).install(),
        Err(AdapterError::NoInstall { .. })
    ));
}

#[test]
fn an_appimage_keeps_its_config_and_log_in_the_xdg_folders() {
    let home = Home::new();
    home.appimage();

    let install = home.install();

    assert_eq!(install.kind, InstallKind::AppImage);
    assert_eq!(install.config, home.path(".config/rpcs3"));
    assert_eq!(install.log(), home.path(".cache/rpcs3/RPCS3.log"));
}

#[test]
fn absolute_xdg_variables_move_the_appimage_s_folders_and_relative_ones_do_not() {
    let home = Home::new();
    home.appimage();
    let mut host = home.host();
    host.env
        .insert("XDG_CONFIG_HOME".into(), home.path("cfg").into_os_string());
    host.env.insert("XDG_CACHE_HOME".into(), "relative".into());

    let install = Rpcs3::new(host).install().expect("an install");

    assert_eq!(install.config, home.path("cfg/rpcs3"));
    assert_eq!(install.log(), home.path(".cache/rpcs3/RPCS3.log"));
}

#[test]
fn the_flatpak_keeps_its_folders_in_its_sandbox() {
    let home = Home::new();
    home.flatpak();

    let install = home.install();

    assert_eq!(install.kind, InstallKind::Flatpak);
    assert_eq!(
        install.config,
        home.path(".var/app/net.rpcs3.RPCS3/config/rpcs3")
    );
    assert_eq!(
        install.log(),
        home.path(".var/app/net.rpcs3.RPCS3/cache/rpcs3/RPCS3.log")
    );
}

#[test]
fn the_install_that_has_been_run_is_the_one_and_else_the_appimage() {
    let home = Home::new();
    home.appimage();
    home.flatpak();
    assert_eq!(home.install().kind, InstallKind::AppImage);

    home.write(".var/app/net.rpcs3.RPCS3/config/rpcs3/config.yml", "");

    assert_eq!(home.install().kind, InstallKind::Flatpak);
}

#[test]
fn dev_hdd0_is_the_folder_vfs_yml_names() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".config/rpcs3/vfs.yml",
        "$(EmulatorDir): \"\"\n/dev_hdd0/: /games/storage/rpcs3/dev_hdd0/\n/dev_flash/: $(EmulatorDir)dev_flash/\n",
    );

    assert_eq!(
        home.install().dev_hdd0().unwrap(),
        PathBuf::from("/games/storage/rpcs3/dev_hdd0/")
    );
}

#[test]
fn the_emulator_dir_in_dev_hdd0_is_the_config_folder_unless_vfs_yml_names_one() {
    let home = Home::new();
    home.appimage();
    home.write(
        ".config/rpcs3/vfs.yml",
        "$(EmulatorDir): \"\"\n/dev_hdd0/: $(EmulatorDir)dev_hdd0/\n",
    );
    assert_eq!(
        home.install().dev_hdd0().unwrap(),
        home.path(".config/rpcs3/dev_hdd0/")
    );

    home.write(
        ".config/rpcs3/vfs.yml",
        "$(EmulatorDir): /data/rpcs3/\n/dev_hdd0/: $(EmulatorDir)dev_hdd0/\n",
    );

    assert_eq!(
        home.install().dev_hdd0().unwrap(),
        PathBuf::from("/data/rpcs3/dev_hdd0/")
    );
}

#[test]
fn no_vfs_yml_or_no_dev_hdd0_in_it_is_rpcs3_s_default() {
    let home = Home::new();
    home.appimage();
    assert_eq!(
        home.install().dev_hdd0().unwrap(),
        home.path(".config/rpcs3/dev_hdd0/")
    );

    home.write(".config/rpcs3/vfs.yml", "/dev_flash/: /x/\n");

    assert_eq!(
        home.install().dev_hdd0().unwrap(),
        home.path(".config/rpcs3/dev_hdd0/")
    );
}

#[test]
fn an_empty_dev_hdd0_or_an_unreadable_vfs_yml_is_an_error_not_the_default() {
    let home = Home::new();
    home.appimage();
    home.write(".config/rpcs3/vfs.yml", "/dev_hdd0/: \"\"\n");
    assert!(home.install().dev_hdd0().is_err());

    fs::remove_file(home.path(".config/rpcs3/vfs.yml")).expect("remove");
    fs::create_dir(home.path(".config/rpcs3/vfs.yml")).expect("a folder in its place");

    assert!(home.install().dev_hdd0().is_err());
}

#[test]
fn the_version_is_read_from_the_line_rpcs3_prints_among_the_rest() {
    let printed = "Found AppImage path: /x\n[TSC calibration] Kernel reports the TSC is reliable.\nDebugger: 0\nRPCS3 0.0.42-19759-ffc50905 Alpha\n";

    assert_eq!(
        Rpcs3::version_in(printed),
        VersionScheme::NumberedBuild.parse("0.0.42-19759")
    );
    assert_eq!(Rpcs3::version_in("RPCS3 Alpha\n"), None);
    assert_eq!(Rpcs3::version_in(""), None);
}

#[test]
fn the_appimage_prints_its_version_with_its_folders_moved_to_the_scratch() {
    let home = Home::new();
    home.appimage();

    let command = home.install().version_command(Path::new("/scratch"));

    assert_eq!(
        command.get_program(),
        home.path("Applications/rpcs3-v0.0.42.AppImage")
    );
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["--version"]);
    let envs: Vec<_> = command.get_envs().collect();
    assert!(envs.contains(&(
        "XDG_CONFIG_HOME".as_ref(),
        Some(Path::new("/scratch/config").as_os_str())
    )));
    assert!(envs.contains(&(
        "XDG_CACHE_HOME".as_ref(),
        Some(Path::new("/scratch/cache").as_os_str())
    )));
}

#[test]
fn the_flatpak_prints_its_version_with_its_folders_in_the_sandbox_s_tmp() {
    let home = Home::new();
    home.flatpak();

    let command = home.install().version_command(Path::new("/scratch"));

    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        [
            "run",
            "--command=env",
            "net.rpcs3.RPCS3",
            "XDG_CONFIG_HOME=/tmp/emukeep-version/config",
            "XDG_CACHE_HOME=/tmp/emukeep-version/cache",
            "rpcs3",
            "--version"
        ]
    );
}

#[test]
fn a_package_is_installed_headless_and_the_flatpak_is_let_read_its_folder() {
    let home = Home::new();
    home.appimage();
    let appimage = home.install().install_command(Path::new("/w/Game.pkg"));
    assert_eq!(
        appimage.get_args().collect::<Vec<_>>(),
        ["--headless", "--installpkg", "/w/Game.pkg"]
    );

    let flatpak_home = Home::new();
    flatpak_home.flatpak();
    let flatpak = flatpak_home
        .install()
        .install_command(Path::new("/w/Game.pkg"));

    assert_eq!(
        flatpak.get_args().collect::<Vec<_>>(),
        [
            "run",
            "--filesystem=/w:ro",
            "net.rpcs3.RPCS3",
            "--headless",
            "--installpkg",
            "/w/Game.pkg"
        ]
    );
}

#[test]
fn the_build_is_read_from_the_header_of_rpcs3_s_log_too() {
    let header = "\u{feff}\u{feff}RPCS3 v0.0.42-19759-ffc50905 Alpha | master\nArchitecture: x64\n";

    assert_eq!(
        Rpcs3::version_in(header),
        Rpcs3::version_in("RPCS3 0.0.42-19759-ffc50905 Alpha\n")
    );
    assert!(Rpcs3::version_in(header).is_some());
}

#[test]
fn the_version_is_what_rpcs3_prints_with_its_folders_moved_aside() {
    let home = Home::new();
    home.appimage();
    let install = home.install();

    let version = install.version(&|command, wait| {
        let set: Vec<_> = command.get_envs().map(|(key, _)| key.to_owned()).collect();
        assert!(set.contains(&"XDG_CONFIG_HOME".into()), "{set:?}");
        assert_eq!(wait, VERSION_WAIT);
        Ok(RunOutput {
            out: "Debugger: 0\nRPCS3 0.0.42-19759-ffc50905 Alpha\n".to_owned(),
            complaint: None,
        })
    });

    assert_eq!(
        version,
        Ok(Rpcs3::version_in("RPCS3 0.0.42-19759-ffc50905 Alpha").expect("a build"))
    );
}

#[test]
fn a_version_rpcs3_cannot_print_is_read_from_its_log_else_says_both_reasons() {
    let home = Home::new();
    home.appimage();
    let install = home.install();
    let no_display = |_: Command, _: Duration| -> Result<RunOutput, String> {
        Err("cannot connect to display".to_owned())
    };

    let missing = install.version(&no_display).expect_err("no log");
    home.write(
        ".cache/rpcs3/RPCS3.log",
        "RPCS3 v0.0.42-19759-ffc50905 Alpha | master\n",
    );
    let from_log = install.version(&no_display);

    assert!(missing.contains("cannot connect to display"), "{missing}");
    assert!(missing.contains("it has no log yet"), "{missing}");
    assert!(from_log.is_ok(), "{from_log:?}");
}
