//! Where Cemu's installs are and what each holds: an AppImage in `~/Applications`, the Flatpak
//! (user and system) and a native install, from fixture homes, an injected environment and a
//! stand-in for the AppImage's own runtime.

mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use emukeep_core::adapters::version::{Version, VersionScheme};
use emukeep_core::adapters::{Adapter, AdapterError, CemuAdapter, Host, InstallKind};
use emukeep_core::intent::{NativeKey, Value};
use support::appimage::StandIn;
use support::homes::{Home, apply, set};

fn version(text: &str) -> Option<Version> {
    VersionScheme::Dotted.parse(text)
}

fn appimage_adapter(home: &Home, runtime: StandIn) -> (CemuAdapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter = CemuAdapter::with_runtime("cemu", Host::at(home.path()), runtime.clone());
    (adapter, runtime)
}

fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

fn config_of(adapter: &CemuAdapter) -> PathBuf {
    adapter.installs()[0].files["settings.xml"]
        .parent()
        .expect("a config folder")
        .to_owned()
}

/// What an AppImage of Cemu 2.6 holds: a binary that says 2.6 and the metainfo upstream still
/// ships, which lists release 2.0.
fn cemu_2_6() -> StandIn {
    StandIn::new()
        .member("usr/bin/Cemu", b"\0libfoo 9.9.9\0Cemu 2.6\0Cemu 1.25.0 or above are supported\0")
        .member(
            "usr/share/metainfo/info.cemu.Cemu.appdata.xml",
            b"<component><id>info.cemu.Cemu</id><releases><release version=\"2.0\" date=\"2022-10-01\"/></releases></component>",
        )
}

#[test]
fn an_appimage_in_applications_is_told_by_its_binary_and_never_by_its_metainfo() {
    let home = Home::from_fixture("cemu-appimage");
    let (adapter, runtime) = appimage_adapter(&home, cemu_2_6());

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(
        installs[0].version,
        version("2.6"),
        "the metainfo says 2.0 and the binary 2.6"
    );
    assert_eq!(
        installs[0].files["settings.xml"],
        home.path().join(".config/Cemu/settings.xml")
    );
    let patterns: Vec<String> = runtime.asked().into_iter().map(|(_, p)| p).collect();
    assert_eq!(
        patterns,
        ["usr/bin/Cemu"],
        "the metainfo is not even unpacked"
    );
}

#[test]
fn an_appimage_whose_binary_names_no_release_or_that_cannot_be_run_is_of_unknown_version() {
    let home = Home::from_fixture("cemu-appimage");
    let dev = StandIn::new().member("usr/bin/Cemu", b"\0Cemu 1.25.0 or above are supported\0");
    for runtime in [dev, StandIn::unrunnable()] {
        let (adapter, _) = appimage_adapter(&home, runtime);

        let installs = adapter.installs();

        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].version, None);
        assert!(installs[0].files.contains_key("settings.xml"));
    }
}

#[test]
fn an_install_of_unknown_version_still_has_its_entries_written() {
    let home = Home::from_fixture("cemu-appimage");
    let (adapter, _) = appimage_adapter(&home, StandIn::unrunnable());
    let key = NativeKey::new("settings.xml", Some("content"), "check_update");

    apply(&adapter, &[set("cemu", &key, Value::Boolean(false))]).expect("applied");

    assert!(
        home.read(".config/Cemu/settings.xml")
            .contains("<check_update>false</check_update>")
    );
}

#[test]
fn an_appimage_is_told_by_its_name_in_any_case_and_nothing_else_in_applications_is_one() {
    let home = Home::from_fixture("cemu-appimage");
    let apps = home.path().join("Applications");
    for name in ["Cemu.AppImage", "CEMU-2.6.APPIMAGE", "cemu.appimage"] {
        fs::write(apps.join(name), "").expect("write an AppImage");
    }
    for name in ["cemu.AppImage.zsync", "not-cemu.AppImage", "cemu-notes.txt"] {
        fs::write(apps.join(name), "").expect("write another file");
    }
    fs::create_dir(apps.join("cemu-dir.AppImage")).expect("a folder is not an AppImage");
    let (adapter, _) = appimage_adapter(&home, cemu_2_6());

    // Three added and the fixture's own `Cemu-2.6.AppImage`.
    assert_eq!(adapter.installs().len(), 4);
}

const APP: &str = "app/info.cemu.Cemu";

#[test]
fn the_user_flatpak_is_an_install_with_its_version_from_its_metainfo_and_its_files_under_var_app() {
    let home = Home::from_fixture("cemu-flatpak");
    let adapter = CemuAdapter::new("cemu", Host::at(home.path()));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(
        installs[0].version,
        version("2.6"),
        "the newest release listed"
    );
    assert_eq!(
        installs[0].files["settings.xml"],
        home.path()
            .join(".var/app/info.cemu.Cemu/config/Cemu/settings.xml")
    );
    assert_eq!(
        installs[0].files["controllerProfiles/controller0.xml"],
        home.path()
            .join(".var/app/info.cemu.Cemu/config/Cemu/controllerProfiles/controller0.xml")
    );
}

#[test]
fn a_system_flatpak_has_the_same_config_as_a_user_one_and_both_are_installs() {
    let home = Home::from_fixture("cemu-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = CemuAdapter::new("cemu", host);
    assert_eq!(adapter.installs().len(), 1, "the user installation is gone");

    let metainfo = user_root
        .join(APP)
        .join("current/active/files/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create the user app");
    fs::write(
        metainfo.join("info.cemu.Cemu.metainfo.xml"),
        "<releases><release version=\"2.4\"/></releases>",
    )
    .expect("write the metainfo");

    let both = adapter.installs();

    assert_eq!(both.len(), 2);
    assert_eq!(both[0].version, version("2.4"), "the user's first");
    assert_eq!(both[1].version, version("2.6"));
    assert_eq!(both[0].files, both[1].files, "one config for both");
}

#[test]
fn a_native_install_is_found_on_the_path_with_its_version_from_its_binary() {
    let home = Home::from_fixture("cemu-native");
    // A package's metainfo beside it says 2.0, as the AppImage's does.
    let metainfo = home.path().join("usr/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create metainfo");
    fs::write(
        metainfo.join("info.cemu.Cemu.metainfo.xml"),
        "<releases><release version=\"2.0\"/></releases>",
    )
    .expect("write");
    let adapter = CemuAdapter::new("cemu", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(installs[0].version, version("2.6"));
    assert_eq!(
        installs[0].files["settings.xml"],
        home.path().join(".config/Cemu/settings.xml")
    );
}

#[test]
fn a_native_binary_called_in_lower_case_is_found_too() {
    let home = Home::from_fixture("cemu-native");
    let bin = home.path().join("usr/bin");
    fs::rename(bin.join("Cemu"), bin.join("cemu")).expect("rename");

    assert_eq!(
        CemuAdapter::new("cemu", native_host(&home))
            .installs()
            .len(),
        1
    );
}

#[test]
fn the_config_and_data_folders_follow_the_xdg_variables_when_they_are_not_empty() {
    let home = Home::from_fixture("cemu-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: [
            ("XDG_CONFIG_HOME".to_owned(), value.into()),
            ("XDG_DATA_HOME".to_owned(), value.into()),
        ]
        .into(),
        ..native_host(&home)
    };

    let absolute = CemuAdapter::new("cemu", host(&elsewhere.display().to_string()));
    assert_eq!(config_of(&absolute), elsewhere.join("Cemu"));

    // Cemu uses the variable as long as it is not empty, as the path it says.
    let relative = CemuAdapter::new("cemu", host("elsewhere"));
    assert_eq!(config_of(&relative), PathBuf::from("elsewhere/Cemu"));

    let empty = CemuAdapter::new("cemu", host(""));
    assert_eq!(config_of(&empty), home.path().join(".config/Cemu"));
}

#[test]
fn the_flatpak_ignores_the_hosts_xdg_variables() {
    let home = Home::from_fixture("cemu-flatpak");
    let host = Host {
        env: [("XDG_CONFIG_HOME".to_owned(), "/elsewhere".into())].into(),
        ..Host::at(home.path())
    };

    assert_eq!(
        config_of(&CemuAdapter::new("cemu", host)),
        home.path().join(".var/app/info.cemu.Cemu/config/Cemu"),
    );
}

#[test]
fn an_install_that_never_ran_has_files_that_are_not_there_and_nothing_is_created() {
    let home = Home::from_fixture("cemu-never-run");
    let (adapter, _) = appimage_adapter(&home, cemu_2_6());
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();
    let opened = adapter.open(&installs[0], "settings.xml");

    assert_eq!(installs.len(), 1);
    let path = &installs[0].files["settings.xml"];
    assert_eq!(*path, home.path().join(".config/Cemu/settings.xml"));
    assert!(
        matches!(opened, Err(AdapterError::NotFound { path: ref found, .. }) if found == path),
        "{:?}",
        opened.err()
    );
    assert!(!home.path().join(".config").exists());
    assert!(!home.path().join(".local").exists());
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn a_machine_with_no_cemu_has_no_install() {
    let home = tempfile::tempdir().expect("temp dir");
    assert!(
        CemuAdapter::new("cemu", Host::at(home.path()))
            .installs()
            .is_empty()
    );
}
