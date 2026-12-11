//! Where DuckStation's installs are and what each holds: an AppImage in `~/Applications`, the
//! Flatpak (user and system) and a native install, from fixture homes, an injected environment
//! and a stand-in for the AppImage's own runtime.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use emukeep_core::adapters::{Adapter, AdapterError, DuckstationAdapter, Host, InstallKind};
use support::appimage::StandIn;
use support::homes::Home;

/// The text a DuckStation binary holds for its version, as the tag and the describe.
const BINARY: &[u8] = b"\x7fELF\0libQt6Core.so.6\x000.1-13119-g77844bb79\x000.1-13119\0";

fn appimage_runtime() -> StandIn {
    StandIn::new().member("usr/bin/duckstation-qt", BINARY)
}

fn appimage_adapter(home: &Home, runtime: StandIn) -> (DuckstationAdapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter =
        DuckstationAdapter::with_runtime("duckstation", Host::at(home.path()), runtime.clone());
    (adapter, runtime)
}

/// A machine whose `PATH` is the fixture home's `usr/bin`, where a native DuckStation is.
fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

fn config_of(adapter: &DuckstationAdapter) -> PathBuf {
    adapter.installs()[0].files["settings.ini"]
        .parent()
        .expect("a data root")
        .to_owned()
}

#[test]
fn an_appimage_in_applications_is_an_install_with_its_files_in_the_data_root() {
    let home = Home::from_fixture("duckstation-appimage");
    let (adapter, runtime) = appimage_adapter(&home, appimage_runtime());

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(
        installs[0].files["settings.ini"],
        home.path().join(".local/share/duckstation/settings.ini")
    );
    assert_eq!(
        runtime.asked(),
        [(
            home.path().join("Applications/DuckStation.AppImage"),
            "usr/bin/duckstation-qt".to_owned()
        )],
        "only the binary is unpacked, from the AppImage's own runtime"
    );
}

#[test]
fn an_appimage_is_told_by_its_name_in_any_case_and_nothing_else_in_applications_is_one() {
    let home = Home::from_fixture("duckstation-appimage");
    let apps = home.path().join("Applications");
    for name in [
        "DuckStation-x64.AppImage",
        "duckstation.appimage",
        "DUCKSTATION-latest.APPIMAGE",
    ] {
        fs::write(apps.join(name), "").expect("write an AppImage");
    }
    for name in [
        "DuckStation.AppImage.zsync",
        "not-duckstation.AppImage",
        "duckstation-notes.txt",
        "pcsx2-Qt.AppImage",
    ] {
        fs::write(apps.join(name), "").expect("write another file");
    }
    fs::create_dir(apps.join("duckstation-dir.AppImage")).expect("a folder is not an AppImage");
    let (adapter, runtime) = appimage_adapter(&home, appimage_runtime());

    let installs = adapter.installs();

    let images: Vec<String> = runtime
        .asked()
        .iter()
        .map(|(image, _)| {
            image
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        images,
        [
            "DUCKSTATION-latest.APPIMAGE",
            "DuckStation-x64.AppImage",
            "DuckStation.AppImage",
            "duckstation.appimage",
        ],
        "in name order"
    );
    assert_eq!(installs.len(), 4);
}

const APP: &str = "app/org.duckstation.DuckStation";

#[test]
fn the_user_flatpak_is_an_install_with_its_files_under_var_app() {
    let home = Home::from_fixture("duckstation-flatpak");
    let adapter = DuckstationAdapter::new("duckstation", Host::at(home.path()));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(
        installs[0].files["settings.ini"],
        home.path()
            .join(".var/app/org.duckstation.DuckStation/config/duckstation/settings.ini")
    );
}

#[test]
fn a_system_flatpak_has_the_same_data_root_as_a_user_one_and_both_are_installs() {
    let home = Home::from_fixture("duckstation-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = DuckstationAdapter::new("duckstation", host);
    assert_eq!(adapter.installs().len(), 1, "the user installation is gone");

    let files = user_root.join(APP).join("current/active/files");
    fs::create_dir_all(files.join("share/metainfo")).expect("create the user app");

    let both = adapter.installs();

    assert_eq!(both.len(), 2);
    assert_eq!(both[0].files, both[1].files, "one data root for both");
}

#[test]
fn a_native_install_is_found_on_the_path() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(
        installs[0].files["settings.ini"],
        home.path().join(".local/share/duckstation/settings.ini")
    );
}

#[test]
fn a_binary_of_another_name_on_the_path_is_not_an_install() {
    let home = Home::from_fixture("duckstation-native");
    let bin = home.path().join("usr/bin");
    fs::rename(bin.join("duckstation-qt"), bin.join("duckstation-nogui")).expect("rename");

    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    assert!(adapter.installs().is_empty());
}

#[test]
fn without_xdg_config_home_the_data_root_is_local_share_and_not_config() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    assert_eq!(
        config_of(&adapter),
        home.path().join(".local/share/duckstation")
    );
}

#[test]
fn an_absolute_xdg_config_home_moves_the_data_root_and_a_relative_or_empty_one_is_ignored() {
    let home = Home::from_fixture("duckstation-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: [("XDG_CONFIG_HOME".to_owned(), value.into())].into(),
        ..native_host(&home)
    };

    let absolute = DuckstationAdapter::new("duckstation", host(&elsewhere.display().to_string()));
    assert_eq!(config_of(&absolute), elsewhere.join("duckstation"));

    for value in ["elsewhere", "", "./elsewhere"] {
        let ignored = DuckstationAdapter::new("duckstation", host(value));
        assert_eq!(
            config_of(&ignored),
            home.path().join(".local/share/duckstation"),
            "{value:?}"
        );
    }
}

#[test]
fn the_xdg_variable_moves_an_appimages_root_as_it_moves_a_native_ones() {
    let home = Home::from_fixture("duckstation-appimage");
    let host = Host {
        env: [("XDG_CONFIG_HOME".to_owned(), "/path/to/config".into())].into(),
        ..Host::at(home.path())
    };
    let adapter =
        DuckstationAdapter::with_runtime("duckstation", host, Arc::new(appimage_runtime()));

    assert_eq!(
        config_of(&adapter),
        Path::new("/path/to/config/duckstation")
    );
}

#[test]
fn the_flatpak_ignores_the_hosts_xdg_variable() {
    let home = Home::from_fixture("duckstation-flatpak");
    let host = Host {
        env: [("XDG_CONFIG_HOME".to_owned(), "/elsewhere".into())].into(),
        ..Host::at(home.path())
    };
    let adapter = DuckstationAdapter::new("duckstation", host);

    assert_eq!(
        config_of(&adapter),
        home.path()
            .join(".var/app/org.duckstation.DuckStation/config/duckstation"),
        "inside the sandbox, the app's own XDG dirs are all there is"
    );
}

#[test]
fn an_install_that_never_ran_has_files_that_are_not_there_and_nothing_is_created() {
    let home = Home::from_fixture("duckstation-never-run");
    let (adapter, _) = appimage_adapter(&home, appimage_runtime());
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();
    let opened = adapter.open(&installs[0], "settings.ini");

    assert_eq!(installs.len(), 1);
    let path = &installs[0].files["settings.ini"];
    assert_eq!(
        *path,
        home.path().join(".local/share/duckstation/settings.ini")
    );
    assert!(
        matches!(opened, Err(AdapterError::NotFound { path: ref found, .. }) if found == path),
        "{:?}",
        opened.err()
    );
    assert!(
        !home.path().join(".local").exists(),
        "no data root was made"
    );
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn a_machine_with_no_duckstation_has_no_install() {
    let home = tempfile::tempdir().expect("temp dir");
    let adapter = DuckstationAdapter::new("duckstation", Host::at(home.path()));
    assert!(adapter.installs().is_empty());
}

#[test]
fn the_input_profiles_that_exist_are_logical_files_under_inputprofiles() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(
        installs[0].files["inputprofiles/Handheld.ini"],
        home.path()
            .join(".local/share/duckstation/inputprofiles/Handheld.ini")
    );
    let profile = adapter
        .open(&installs[0], "inputprofiles/Handheld.ini")
        .expect("a profile opens as plain INI");
    assert!(!profile.changed());
}
