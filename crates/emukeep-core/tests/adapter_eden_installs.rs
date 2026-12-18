//! Where Eden's installs are and what each holds: an AppImage in `~/Applications`, the Flatpak
//! (user and system) and a native install, from fixture homes, an injected environment and a
//! stand-in for the AppImage's own runtime.

mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use emukeep_core::adapters::version::{Version, VersionScheme};
use emukeep_core::adapters::{Adapter, AdapterError, EdenAdapter, Host, InstallKind};
use support::appimage::StandIn;
use support::homes::Home;

fn version(text: &str) -> Option<Version> {
    VersionScheme::DottedRc.parse(text)
}

fn appimage_adapter(home: &Home, runtime: StandIn) -> (EdenAdapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter = EdenAdapter::with_runtime("eden", Host::at(home.path()), runtime.clone());
    (adapter, runtime)
}

fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

fn config_of(adapter: &EdenAdapter) -> PathBuf {
    adapter.installs()[0].files["qt-config.ini"]
        .parent()
        .expect("a config folder")
        .to_owned()
}

#[test]
fn an_appimage_in_applications_is_an_install_with_its_version_from_the_metainfo_inside_it() {
    let home = Home::from_fixture("eden-appimage");
    let (adapter, runtime) = appimage_adapter(&home, StandIn::new().eden_release("v0.2.1"));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(installs[0].version, version("0.2.1"));
    assert_eq!(
        installs[0].files["qt-config.ini"],
        home.path().join(".config/eden/qt-config.ini")
    );
    assert_eq!(
        runtime.asked().len(),
        1,
        "the binary is not unpacked when the metainfo says"
    );
}

#[test]
fn an_appimage_without_a_release_list_is_told_by_the_text_of_its_binary() {
    let home = Home::from_fixture("eden-appimage");
    let runtime = StandIn::new()
        .member(
            "usr/share/metainfo/dev.eden_emu.eden.metainfo.xml",
            b"<component><id>dev.eden_emu.eden</id></component>",
        )
        .member(
            "usr/bin/eden",
            b"\0libfoo 9.9.9\0Eden v0.0.4-rc2 \0v0.0.4-rc2\0",
        );
    let (adapter, runtime) = appimage_adapter(&home, runtime);

    let installs = adapter.installs();

    assert_eq!(installs[0].version, version("0.0.4-rc2"));
    let patterns: Vec<String> = runtime.asked().into_iter().map(|(_, p)| p).collect();
    assert_eq!(patterns, ["usr/share/metainfo/*.xml", "usr/bin/eden"]);
}

#[test]
fn a_sharun_appimage_is_told_by_the_text_of_its_shared_binary() {
    // Eden's official AppImages (0.2.1) are sharun bundles: no `usr/`, no metainfo, `bin/eden`
    // a launcher and the build itself at `shared/bin/eden`.
    let home = Home::from_fixture("eden-appimage");
    let runtime = StandIn::new()
        .member("bin/eden", b"\0sharun launcher\0")
        .member("shared/bin/eden", b"\0v0.2.1\0Eden v0.2.1 \x0058c1e20ee5\0");
    let (adapter, runtime) = appimage_adapter(&home, runtime);

    let installs = adapter.installs();

    assert_eq!(installs[0].version, version("0.2.1"));
    let patterns: Vec<String> = runtime.asked().into_iter().map(|(_, p)| p).collect();
    assert_eq!(
        patterns,
        [
            "usr/share/metainfo/*.xml",
            "usr/bin/eden",
            "shared/bin/eden"
        ]
    );
}

#[test]
fn an_appimage_of_a_dev_build_or_that_cannot_be_run_is_an_install_of_unknown_version() {
    let home = Home::from_fixture("eden-appimage");
    let dev = StandIn::new().member("usr/bin/eden", b"\0Eden Nightly 3c303d6a1b-master \0");
    for runtime in [dev, StandIn::unrunnable()] {
        let (adapter, _) = appimage_adapter(&home, runtime);

        let installs = adapter.installs();

        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].version, None);
        assert!(installs[0].files.contains_key("qt-config.ini"));
    }
}

#[test]
fn an_appimage_is_told_by_its_name_in_any_case_and_nothing_else_in_applications_is_one() {
    let home = Home::from_fixture("eden-appimage");
    let apps = home.path().join("Applications");
    for name in ["Eden.AppImage", "EDEN-v0.2.1.APPIMAGE", "eden.appimage"] {
        fs::write(apps.join(name), "").expect("write an AppImage");
    }
    for name in ["eden.AppImage.zsync", "not-eden.AppImage", "eden-notes.txt"] {
        fs::write(apps.join(name), "").expect("write another file");
    }
    fs::create_dir(apps.join("eden-dir.AppImage")).expect("a folder is not an AppImage");
    let (adapter, _) = appimage_adapter(&home, StandIn::new().eden_release("v0.2.1"));

    // Three added and the fixture's own `eden-0.2.1-...AppImage`.
    assert_eq!(adapter.installs().len(), 4);
}

const APP: &str = "app/dev.eden_emu.eden";

#[test]
fn the_user_flatpak_is_an_install_with_its_version_and_its_files_under_var_app() {
    let home = Home::from_fixture("eden-flatpak");
    let adapter = EdenAdapter::new("eden", Host::at(home.path()));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(installs[0].version, version("0.2.1"));
    assert_eq!(
        installs[0].files["qt-config.ini"],
        home.path()
            .join(".var/app/dev.eden_emu.eden/config/eden/qt-config.ini")
    );
    assert_eq!(
        installs[0].files["input/Handheld.ini"],
        home.path()
            .join(".var/app/dev.eden_emu.eden/config/eden/input/Handheld.ini")
    );
}

#[test]
fn a_system_flatpak_has_the_same_config_as_a_user_one_and_both_are_installs() {
    let home = Home::from_fixture("eden-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = EdenAdapter::new("eden", host);
    assert_eq!(adapter.installs().len(), 1, "the user installation is gone");

    let metainfo = user_root
        .join(APP)
        .join("current/active/files/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create the user app");
    fs::write(
        metainfo.join("dev.eden_emu.eden.metainfo.xml"),
        "<releases><release version=\"v0.2.0-rc2\"/></releases>",
    )
    .expect("write the metainfo");

    let both = adapter.installs();

    assert_eq!(both.len(), 2);
    assert_eq!(both[0].version, version("0.2.0-rc2"), "the user's first");
    assert_eq!(both[1].version, version("0.2.1"));
    assert_eq!(both[0].files, both[1].files, "one config for both");
}

#[test]
fn a_native_install_is_found_on_the_path_with_its_version_from_the_metainfo_beside_it() {
    let home = Home::from_fixture("eden-native");
    let adapter = EdenAdapter::new("eden", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(installs[0].version, version("0.2.1"));
    assert_eq!(
        installs[0].files["qt-config.ini"],
        home.path().join(".config/eden/qt-config.ini")
    );
}

#[test]
fn a_native_install_without_metainfo_is_told_by_the_text_of_its_binary() {
    let home = Home::from_fixture("eden-native");
    fs::remove_file(
        home.path()
            .join("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml"),
    )
    .expect("remove the metainfo");
    fs::write(home.path().join("usr/bin/eden"), b"\0Eden v0.1.1 \0").expect("write the binary");
    let adapter = EdenAdapter::new("eden", native_host(&home));

    assert_eq!(adapter.installs()[0].version, version("0.1.1"));

    fs::write(home.path().join("usr/bin/eden"), b"no build name").expect("write the binary");
    assert_eq!(adapter.installs()[0].version, None);
}

#[test]
fn a_native_installs_version_is_not_taken_from_another_apps_metainfo() {
    let home = Home::from_fixture("eden-native");
    let metainfo = home.path().join("usr/share/metainfo");
    for name in [
        "org.example.Calendar.metainfo.xml",
        "dev.eden_emu.edenx.xml",
    ] {
        fs::write(
            metainfo.join(name),
            "<releases><release version=\"9.9.9\"/></releases>",
        )
        .expect("write another app's metainfo");
    }
    let adapter = EdenAdapter::new("eden", native_host(&home));

    assert_eq!(adapter.installs()[0].version, version("0.2.1"));

    fs::remove_file(metainfo.join("dev.eden_emu.eden.metainfo.xml")).expect("remove the metainfo");
    fs::write(home.path().join("usr/bin/eden"), "").expect("empty binary");
    assert_eq!(
        adapter.installs()[0].version,
        None,
        "another app's is not Eden's"
    );
}

#[test]
fn an_absolute_xdg_config_home_moves_the_config_and_xdg_data_home_the_data_and_a_relative_one_is_ignored()
 {
    let home = Home::from_fixture("eden-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: [
            ("XDG_CONFIG_HOME".to_owned(), value.into()),
            ("XDG_DATA_HOME".to_owned(), value.into()),
        ]
        .into(),
        ..native_host(&home)
    };

    let absolute = EdenAdapter::new("eden", host(&elsewhere.display().to_string()));
    assert_eq!(config_of(&absolute), elsewhere.join("eden"));

    let relative = EdenAdapter::new("eden", host("elsewhere"));
    assert_eq!(config_of(&relative), home.path().join(".config/eden"));
}

#[test]
fn the_flatpak_ignores_the_hosts_xdg_variables() {
    let home = Home::from_fixture("eden-flatpak");
    let host = Host {
        env: [("XDG_CONFIG_HOME".to_owned(), "/elsewhere".into())].into(),
        ..Host::at(home.path())
    };

    assert_eq!(
        config_of(&EdenAdapter::new("eden", host)),
        home.path().join(".var/app/dev.eden_emu.eden/config/eden"),
        "inside the sandbox, the app's own XDG dirs are all there is"
    );
}

#[test]
fn an_install_that_never_ran_has_files_that_are_not_there_and_nothing_is_created() {
    let home = Home::from_fixture("eden-never-run");
    let (adapter, _) = appimage_adapter(&home, StandIn::new().eden_release("v0.2.1"));
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();
    let opened = adapter.open(&installs[0], "qt-config.ini");

    assert_eq!(installs.len(), 1);
    let path = &installs[0].files["qt-config.ini"];
    assert_eq!(*path, home.path().join(".config/eden/qt-config.ini"));
    assert!(
        matches!(opened, Err(AdapterError::NotFound { path: ref found, .. }) if found == path),
        "{:?}",
        opened.err()
    );
    assert!(
        !home.path().join(".config").exists(),
        "no config folder was made"
    );
    assert!(
        !home.path().join(".local").exists(),
        "no data folder was made"
    );
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn a_machine_with_no_eden_has_no_install() {
    let home = tempfile::tempdir().expect("temp dir");
    assert!(
        EdenAdapter::new("eden", Host::at(home.path()))
            .installs()
            .is_empty()
    );
}

#[test]
fn the_input_profiles_that_exist_are_logical_files_under_input() {
    let home = Home::from_fixture("eden-native");
    let adapter = EdenAdapter::new("eden", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(
        installs[0].files["input/Handheld.ini"],
        home.path().join(".config/eden/input/Handheld.ini")
    );
    let profile = adapter
        .open(&installs[0], "input/Handheld.ini")
        .expect("a profile opens as Qt-INI");
    assert!(!profile.changed());
}
