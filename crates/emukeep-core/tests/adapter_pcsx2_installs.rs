//! Where PCSX2's installs are and what each holds: an AppImage in `~/Applications`, the Flatpak
//! (user and system) and a native install, from fixture homes, an injected environment and a
//! stand-in for the AppImage's own runtime.

mod support;

use std::fs;
use std::sync::Arc;

use emukeep_core::adapters::version::VersionScheme;
use emukeep_core::adapters::{Adapter, AdapterError, Host, InstallKind, Pcsx2Adapter};
use support::appimage::StandIn;
use support::homes::Home;

fn version(text: &str) -> Option<emukeep_core::adapters::version::Version> {
    VersionScheme::DottedTag.parse(text)
}

fn appimage_adapter(home: &Home, runtime: StandIn) -> (Pcsx2Adapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter = Pcsx2Adapter::with_runtime("pcsx2", Host::at(home.path()), runtime.clone());
    (adapter, runtime)
}

#[test]
fn an_appimage_in_applications_is_an_install_with_its_version_from_the_metainfo_inside_it() {
    let home = Home::from_fixture("pcsx2-appimage");
    let (adapter, runtime) = appimage_adapter(&home, StandIn::new().release("v2.9.219"));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(installs[0].version, version("2.9.219"));
    assert_eq!(
        installs[0].files["PCSX2.ini"],
        home.path().join(".config/PCSX2/inis/PCSX2.ini")
    );
    assert_eq!(
        runtime.asked(),
        [(
            home.path().join("Applications/pcsx2-Qt.AppImage"),
            "usr/share/metainfo/*.xml".to_owned()
        )],
        "only the metainfo is unpacked, from the AppImage's own runtime"
    );
}

#[test]
fn an_appimage_is_told_by_its_name_in_any_case_and_nothing_else_in_applications_is_one() {
    let home = Home::from_fixture("pcsx2-appimage");
    let apps = home.path().join("Applications");
    for name in [
        "PCSX2-v2.9.219-linux-appimage-x64-Qt.AppImage",
        "pcsx2.appimage",
        "PCSX2.APPIMAGE",
    ] {
        fs::write(apps.join(name), "").expect("write an AppImage");
    }
    for name in [
        "pcsx2-Qt.AppImage.zsync",
        "not-pcsx2.AppImage",
        "pcsx2-notes.txt",
        "Cemu.AppImage",
    ] {
        fs::write(apps.join(name), "").expect("write another file");
    }
    fs::create_dir(apps.join("pcsx2-dir.AppImage")).expect("a folder is not an AppImage");
    let (adapter, runtime) = appimage_adapter(&home, StandIn::new().release("v2.9.219"));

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
            "PCSX2-v2.9.219-linux-appimage-x64-Qt.AppImage",
            "PCSX2.APPIMAGE",
            "pcsx2-Qt.AppImage",
            "pcsx2.appimage",
        ],
        "in name order"
    );
    assert_eq!(installs.len(), 4);
}

const APP: &str = "app/net.pcsx2.PCSX2";

#[test]
fn the_user_flatpak_is_an_install_with_its_version_and_its_files_under_var_app() {
    let home = Home::from_fixture("pcsx2-flatpak");
    let adapter = Pcsx2Adapter::new("pcsx2", Host::at(home.path()));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(installs[0].version, version("2.9.219"));
    assert_eq!(
        installs[0].files["PCSX2.ini"],
        home.path()
            .join(".var/app/net.pcsx2.PCSX2/config/PCSX2/inis/PCSX2.ini")
    );
}

#[test]
fn a_system_flatpak_has_the_same_data_dir_as_a_user_one_and_both_are_installs() {
    let home = Home::from_fixture("pcsx2-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = Pcsx2Adapter::new("pcsx2", host);
    assert_eq!(adapter.installs().len(), 1, "the user installation is gone");

    let metainfo = user_root
        .join(APP)
        .join("current/active/files/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create the user app");
    fs::write(
        metainfo.join("net.pcsx2.PCSX2.metainfo.xml"),
        "<releases><release version=\"v2.7.1\"/></releases>",
    )
    .expect("write the metainfo");

    let both = adapter.installs();

    assert_eq!(both.len(), 2);
    assert_eq!(both[0].version, version("2.7.1"), "the user's first");
    assert_eq!(
        both[1].version,
        version("v2.9.219"),
        "with or without its v"
    );
    assert_eq!(both[0].files, both[1].files, "one data dir for both");
}

/// A machine whose `PATH` is the fixture home's `usr/bin`, where a native PCSX2 is.
fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

#[test]
fn a_native_install_is_found_on_the_path_with_its_version_from_the_metainfo_beside_it() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = Pcsx2Adapter::new("pcsx2", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(installs[0].version, version("2.9.219"));
    assert_eq!(
        installs[0].files["PCSX2.ini"],
        home.path().join(".config/PCSX2/inis/PCSX2.ini")
    );
}

#[test]
fn a_native_installs_version_is_not_taken_from_another_apps_metainfo() {
    let home = Home::from_fixture("pcsx2-native");
    let metainfo = home.path().join("usr/share/metainfo");
    for name in ["org.example.Calendar.metainfo.xml", "net.pcsx2.PCSX2x.xml"] {
        fs::write(
            metainfo.join(name),
            "<releases><release version=\"2026.10.23\"/></releases>",
        )
        .expect("write another app's metainfo");
    }
    let adapter = Pcsx2Adapter::new("pcsx2", native_host(&home));

    assert_eq!(adapter.installs()[0].version, version("2.9.219"));
}

fn config_of(adapter: &Pcsx2Adapter) -> std::path::PathBuf {
    adapter.installs()[0].files["PCSX2.ini"]
        .parent()
        .and_then(std::path::Path::parent)
        .expect("a data root")
        .to_owned()
}

#[test]
fn an_absolute_xdg_config_home_moves_the_data_root_and_a_relative_one_is_ignored() {
    let home = Home::from_fixture("pcsx2-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: [("XDG_CONFIG_HOME".to_owned(), value.into())].into(),
        ..native_host(&home)
    };

    let absolute = Pcsx2Adapter::new("pcsx2", host(&elsewhere.display().to_string()));
    assert_eq!(config_of(&absolute), elsewhere.join("PCSX2"));

    let relative = Pcsx2Adapter::new("pcsx2", host("elsewhere"));
    assert_eq!(config_of(&relative), home.path().join(".config/PCSX2"));
}

#[test]
fn the_flatpak_ignores_the_hosts_xdg_variable() {
    let home = Home::from_fixture("pcsx2-flatpak");
    let host = Host {
        env: [("XDG_CONFIG_HOME".to_owned(), "/elsewhere".into())].into(),
        ..Host::at(home.path())
    };
    let adapter = Pcsx2Adapter::new("pcsx2", host);

    assert_eq!(
        config_of(&adapter),
        home.path().join(".var/app/net.pcsx2.PCSX2/config/PCSX2"),
        "inside the sandbox, the app's own XDG dirs are all there is"
    );
}

#[test]
fn an_appimage_that_cannot_be_run_is_an_install_of_unknown_version() {
    let home = Home::from_fixture("pcsx2-appimage");
    let (adapter, _) = appimage_adapter(&home, StandIn::unrunnable());

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(installs[0].version, None);
    assert!(
        installs[0].files.contains_key("PCSX2.ini"),
        "its files are still known"
    );
}

#[test]
fn an_install_that_never_ran_has_files_that_are_not_there_and_nothing_is_created() {
    let home = Home::from_fixture("pcsx2-never-run");
    let (adapter, _) = appimage_adapter(&home, StandIn::new().release("v2.9.219"));
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();
    let opened = adapter.open(&installs[0], "PCSX2.ini");

    assert_eq!(installs.len(), 1);
    let path = &installs[0].files["PCSX2.ini"];
    assert_eq!(*path, home.path().join(".config/PCSX2/inis/PCSX2.ini"));
    assert!(
        matches!(opened, Err(AdapterError::NotFound { path: ref found, .. }) if found == path),
        "{:?}",
        opened.err()
    );
    assert!(
        !home.path().join(".config").exists(),
        "no data dir was made"
    );
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn a_machine_with_no_pcsx2_has_no_install() {
    let home = tempfile::tempdir().expect("temp dir");
    let adapter = Pcsx2Adapter::new("pcsx2", Host::at(home.path()));
    assert!(adapter.installs().is_empty());
}

#[test]
fn the_input_profiles_that_exist_are_logical_files_under_inputprofiles() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = Pcsx2Adapter::new("pcsx2", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(
        installs[0].files["inputprofiles/Handheld.ini"],
        home.path().join(".config/PCSX2/inputprofiles/Handheld.ini")
    );
    let profile = adapter
        .open(&installs[0], "inputprofiles/Handheld.ini")
        .expect("a profile opens as plain INI");
    assert!(!profile.changed());
}

/// Sets `PCSX2.ini [Folders] InputProfiles` to `value` (the key is dropped for `None`), puts the
/// fixture's profile in `folder`, and returns where the install says the profile is.
fn profile_with_folder(
    home: &Home,
    value: Option<&str>,
    folder: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let ini = home.path().join(".config/PCSX2/inis/PCSX2.ini");
    let text = fs::read_to_string(&ini).expect("read the ini");
    let text = match value {
        Some(value) => text.replace(
            "InputProfiles = inputprofiles",
            &format!("InputProfiles = {value}"),
        ),
        None => text.replace("InputProfiles = inputprofiles\n", ""),
    };
    fs::write(ini, text).expect("write the ini");
    fs::create_dir_all(folder).expect("create the folder");
    fs::copy(
        home.path().join(".config/PCSX2/inputprofiles/Handheld.ini"),
        folder.join("Handheld.ini"),
    )
    .expect("copy the profile");
    let adapter = Pcsx2Adapter::new("pcsx2", native_host(home));
    adapter.installs()[0]
        .files
        .get("inputprofiles/Handheld.ini")
        .cloned()
}

#[test]
fn a_moved_input_profiles_folder_is_followed_relative_to_the_data_root() {
    let home = Home::from_fixture("pcsx2-native");
    let folder = home.path().join(".config/PCSX2/moved/profiles");

    let found = profile_with_folder(&home, Some("moved/profiles"), &folder);

    assert_eq!(found, Some(folder.join("Handheld.ini")));
}

#[test]
fn a_moved_input_profiles_folder_is_followed_when_absolute() {
    let home = Home::from_fixture("pcsx2-native");
    let folder = home.path().join("elsewhere/profiles");

    let found = profile_with_folder(&home, Some(&folder.display().to_string()), &folder);

    assert_eq!(found, Some(folder.join("Handheld.ini")));
}

#[test]
fn a_missing_input_profiles_key_means_the_default_folder() {
    let home = Home::from_fixture("pcsx2-native");
    let folder = home.path().join(".config/PCSX2/inputprofiles");

    let found = profile_with_folder(&home, None, &folder);

    assert_eq!(found, Some(folder.join("Handheld.ini")));
}
