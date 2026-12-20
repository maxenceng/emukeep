//! Where RetroArch's installs are and what each holds: an AppImage in `~/Applications`, the
//! Flatpak (user and system) and a native install, from fixture homes, an injected environment
//! and a stand-in for the AppImage's own runtime.

mod support;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;

use emukeep_core::adapters::version::{Version, VersionScheme};
use emukeep_core::adapters::{Adapter, AdapterError, Host, InstallKind, RetroArchAdapter};
use support::appimage::StandIn;
use support::homes::Home;
use support::retroarch::{appimage, flatpak, native, native_host};

fn version(text: &str) -> Option<Version> {
    VersionScheme::Dotted.parse(text)
}

#[test]
fn a_native_install_is_found_on_the_path_with_its_version_from_the_text_of_its_binary() {
    let home = Home::from_fixture("retroarch-native");

    let installs = native(&home).installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(installs[0].version, version("1.22.2"));
    assert_eq!(
        installs[0].files["retroarch.cfg"],
        home.path().join(".config/retroarch/retroarch.cfg")
    );
}

#[test]
fn a_binary_with_no_version_in_it_or_two_is_an_install_of_unknown_version() {
    let home = Home::from_fixture("retroarch-native");
    fs::write(home.path().join("usr/bin/retroarch"), "\0nothing here\0").expect("write");
    assert_eq!(native(&home).installs()[0].version, None);

    fs::write(
        home.path().join("usr/bin/retroarch"),
        "[INFO] Version: 1.22.2\n[INFO] Git: x\0[INFO] Version: 1.21.0\n[INFO] Git: x",
    )
    .expect("write");
    let installs = native(&home).installs();
    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].version, None);
}

#[test]
fn xdg_config_home_moves_the_config_when_it_is_absolute_and_is_ignored_when_it_is_not() {
    let home = Home::from_fixture("retroarch-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: BTreeMap::from([("XDG_CONFIG_HOME".to_owned(), OsString::from(value))]),
        ..native_host(&home)
    };

    let moved = RetroArchAdapter::new("retroarch", host(&elsewhere.display().to_string()));
    assert_eq!(
        moved.installs()[0].files["retroarch.cfg"],
        elsewhere.join("retroarch/retroarch.cfg")
    );

    let relative = RetroArchAdapter::new("retroarch", host("relative/dir"));
    assert_eq!(
        relative.installs()[0].files["retroarch.cfg"],
        home.path().join(".config/retroarch/retroarch.cfg")
    );
}

#[test]
fn the_older_dot_retroarch_cfg_in_the_home_is_the_config_only_when_the_new_one_is_not_there() {
    let home = Home::from_fixture("retroarch-native");
    let legacy = home.path().join(".retroarch.cfg");
    fs::write(&legacy, "video_driver = \"gl\"\n").expect("write");
    assert_eq!(
        native(&home).installs()[0].files["retroarch.cfg"],
        home.path().join(".config/retroarch/retroarch.cfg"),
        "the new one wins"
    );

    fs::remove_file(home.path().join(".config/retroarch/retroarch.cfg")).expect("remove");
    assert_eq!(native(&home).installs()[0].files["retroarch.cfg"], legacy);
}

#[test]
fn the_user_flatpak_is_an_install_with_its_version_by_app_id_and_its_config_under_var_app() {
    let home = Home::from_fixture("retroarch-flatpak");

    let installs = flatpak(&home).installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    // The stale `com.libretro.RetroArch` metainfo beside it lists only 1.9.11.
    assert_eq!(installs[0].version, version("1.22.2"));
    assert_eq!(
        installs[0].files["retroarch.cfg"],
        home.path()
            .join(".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg")
    );
}

#[test]
fn a_flatpak_without_metainfo_is_read_from_its_binary() {
    let home = Home::from_fixture("retroarch-flatpak");
    let files = home
        .path()
        .join(".local/share/flatpak/app/org.libretro.RetroArch/current/active/files");
    fs::remove_file(files.join("share/metainfo/org.libretro.RetroArch.metainfo.xml"))
        .expect("remove");
    fs::write(
        files.join("bin/retroarch"),
        "[INFO] Version: 1.21.0\n[INFO] Git: x\0",
    )
    .expect("write");

    assert_eq!(flatpak(&home).installs()[0].version, version("1.21.0"));
}

#[test]
fn a_system_flatpak_has_the_users_config_and_both_are_installs() {
    let home = Home::from_fixture("retroarch-flatpak");
    let app = "app/org.libretro.RetroArch";
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(app), system_root.join(app)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = RetroArchAdapter::new("retroarch", host);
    assert_eq!(adapter.installs().len(), 1, "the user installation is gone");

    let metainfo = user_root
        .join(app)
        .join("current/active/files/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create the user app");
    fs::write(
        metainfo.join("org.libretro.RetroArch.metainfo.xml"),
        "<id>org.libretro.RetroArch</id><releases><release version=\"1.21.0\"/></releases>",
    )
    .expect("write the metainfo");

    let both = adapter.installs();

    assert_eq!(both.len(), 2);
    assert_eq!(both[0].version, version("1.21.0"), "the user's first");
    assert_eq!(both[1].version, version("1.22.2"));
    assert_eq!(both[0].files, both[1].files, "one config for both");
}

#[test]
fn an_appimage_in_applications_is_an_install_with_its_version_from_the_text_of_its_binary() {
    let home = Home::from_fixture("retroarch-appimage");
    let (adapter, runtime) = appimage(&home, StandIn::new().retroarch_release("1.22.2"));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(installs[0].version, version("1.22.2"));
    assert_eq!(
        installs[0].files["retroarch.cfg"],
        home.path().join(".config/retroarch/retroarch.cfg")
    );
    let patterns: Vec<String> = runtime.asked().into_iter().map(|(_, p)| p).collect();
    assert_eq!(patterns, ["usr/bin/retroarch"]);
}

#[test]
fn an_appimage_that_holds_no_version_or_cannot_be_run_is_an_install_of_unknown_version() {
    let home = Home::from_fixture("retroarch-appimage");
    for runtime in [
        StandIn::new().member("usr/bin/retroarch", b"\0RetroArch-WIMP/1.22.2\0"),
        StandIn::unrunnable(),
    ] {
        let (adapter, _) = appimage(&home, runtime);

        let installs = adapter.installs();

        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].version, None);
        assert!(installs[0].files.contains_key("retroarch.cfg"));
    }
}

#[test]
fn an_appimage_is_told_by_its_name_in_any_case_and_nothing_else_in_applications_is_one() {
    let home = Home::from_fixture("retroarch-appimage");
    let apps = home.path().join("Applications");
    for name in [
        "RetroArch.AppImage",
        "RETROARCH-1.22.2.APPIMAGE",
        "retroarch-x86_64.appimage",
    ] {
        fs::write(apps.join(name), "").expect("write an AppImage");
    }
    for name in [
        "retroarch.AppImage.zsync",
        "not-retroarch.AppImage",
        "retroarch-notes.txt",
    ] {
        fs::write(apps.join(name), "").expect("write another file");
    }
    fs::create_dir(apps.join("retroarch-dir.AppImage")).expect("a folder is not an AppImage");
    let (adapter, _) = appimage(&home, StandIn::new().retroarch_release("1.22.2"));

    // Three added and the fixture's own `retroarch.AppImage`.
    assert_eq!(adapter.installs().len(), 4);
}

#[test]
fn an_appimage_with_a_home_folder_beside_it_reads_its_config_there_and_not_the_users() {
    let home = Home::from_fixture("retroarch-appimage");
    let portable = home.path().join("Applications/retroarch.AppImage.home");
    fs::create_dir_all(&portable).expect("create the home");
    let host = Host {
        env: BTreeMap::from([(
            "XDG_CONFIG_HOME".to_owned(),
            OsString::from(home.path().join("elsewhere")),
        )]),
        ..Host::at(home.path())
    };
    let adapter = RetroArchAdapter::with_runtime(
        "retroarch",
        host,
        std::sync::Arc::new(StandIn::new().retroarch_release("1.22.2")),
    );

    assert_eq!(
        adapter.installs()[0].files["retroarch.cfg"],
        portable.join(".config/retroarch/retroarch.cfg")
    );
}

#[test]
fn a_never_run_install_has_no_config_to_open_and_nothing_is_created() {
    let home = Home::from_fixture("retroarch-never-run");
    let (adapter, _) = appimage(&home, StandIn::new().retroarch_release("1.22.2"));
    let install = &adapter.installs()[0];

    for file in ["retroarch.cfg", "Flycast.opt", "Flycast/Folder.cfg"] {
        let err = adapter.open(install, file).err().expect("not found");
        assert!(
            matches!(&err, AdapterError::NotFound { file: found, .. } if found == "retroarch.cfg"),
            "{file}: {err:?}"
        );
    }
    assert!(!home.path().join(".config").exists());
}

#[test]
fn no_install_when_nothing_is_there() {
    let home = Home::from_fixture("retroarch-never-run");
    fs::remove_file(home.path().join("Applications/RetroArch.AppImage")).expect("remove");
    let adapter = RetroArchAdapter::new("retroarch", Host::at(home.path()));
    assert!(adapter.installs().is_empty());
}
