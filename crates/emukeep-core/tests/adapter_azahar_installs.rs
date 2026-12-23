//! Where Azahar's installs are and what each holds: an AppImage in `~/Applications`, the Flatpak
//! (user and system) and a native install, from fixture homes, an injected environment and a
//! stand-in for the AppImage's own runtime.

mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use emukeep_core::adapters::version::{Version, VersionScheme};
use emukeep_core::adapters::{Adapter, AdapterError, AzaharAdapter, Host, InstallKind};
use support::appimage::StandIn;
use support::homes::Home;

const GAME: &str = "0004000000033500";

fn version(text: &str) -> Option<Version> {
    VersionScheme::DottedPre.parse(text)
}

fn appimage_adapter(home: &Home, runtime: StandIn) -> (AzaharAdapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter = AzaharAdapter::with_runtime("azahar", Host::at(home.path()), runtime.clone());
    (adapter, runtime)
}

fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

fn config_of(adapter: &AzaharAdapter) -> PathBuf {
    adapter.installs()[0].files["qt-config.ini"]
        .parent()
        .expect("a config folder")
        .to_owned()
}

/// Where the adapter would put the cheat file of the game, which is in the data folder.
fn data_of(adapter: &AzaharAdapter) -> PathBuf {
    use emukeep_core::adapters::{GameFiles, Run};
    use emukeep_core::intent::Content;
    let install = &adapter.installs()[0];
    let source = support::duckstation::files(&[("cheats/a.txt", "[A]\n1\n")]);
    let mut files = GameFiles::new(
        adapter
            .open_game(install, GAME, "custom.ini")
            .expect("opened"),
    );
    adapter
        .stage_content(
            install,
            GAME,
            &mut files,
            source.path(),
            &Content::Place("cheats/a.txt".into()),
            &Run::empty(),
        )
        .expect("staged");
    files.beside[0]
        .path
        .parent()
        .and_then(|cheats| cheats.parent())
        .expect("the data folder")
        .to_owned()
}

#[test]
fn an_appimage_in_applications_is_an_install_with_its_version_from_the_text_of_its_binary() {
    let home = Home::from_fixture("azahar-appimage");
    let (adapter, runtime) = appimage_adapter(&home, StandIn::new().azahar_release("2127.1.1"));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::AppImage);
    assert_eq!(installs[0].version, version("2127.1.1"));
    assert_eq!(
        installs[0].files["qt-config.ini"],
        home.path().join(".config/azahar-emu/qt-config.ini")
    );
    let patterns: Vec<String> = runtime.asked().into_iter().map(|(_, p)| p).collect();
    assert_eq!(patterns, ["usr/bin/azahar"]);
}

#[test]
fn an_appimage_of_a_dev_build_or_that_cannot_be_run_is_an_install_of_unknown_version() {
    let home = Home::from_fixture("azahar-appimage");
    let dev = StandIn::new().member("usr/bin/azahar", b"\0Azahar 5f88522\0libfoo 1.2.3\0");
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
    let home = Home::from_fixture("azahar-appimage");
    let apps = home.path().join("Applications");
    for name in [
        "Azahar.AppImage",
        "AZAHAR-2127.1.1.APPIMAGE",
        "azahar-x86_64.appimage",
    ] {
        fs::write(apps.join(name), "").expect("write an AppImage");
    }
    for name in [
        "azahar.AppImage.zsync",
        "not-azahar.AppImage",
        "azahar-notes.txt",
    ] {
        fs::write(apps.join(name), "").expect("write another file");
    }
    fs::create_dir(apps.join("azahar-dir.AppImage")).expect("a folder is not an AppImage");
    let (adapter, _) = appimage_adapter(&home, StandIn::new().azahar_release("2127.1.1"));

    // Three added and the fixture's own `azahar.AppImage`.
    assert_eq!(adapter.installs().len(), 4);
}

const APP: &str = "app/org.azahar_emu.Azahar";

#[test]
fn the_user_flatpak_is_an_install_with_its_version_and_its_files_under_var_app() {
    let home = Home::from_fixture("azahar-flatpak");
    let adapter = AzaharAdapter::new("azahar", Host::at(home.path()));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(installs[0].version, version("2127.1.1"));
    assert_eq!(
        installs[0].files["qt-config.ini"],
        home.path()
            .join(".var/app/org.azahar_emu.Azahar/config/azahar-emu/qt-config.ini")
    );
    assert_eq!(
        data_of(&adapter),
        home.path()
            .join(".var/app/org.azahar_emu.Azahar/data/azahar-emu")
    );
}

#[test]
fn a_system_flatpak_has_the_same_config_as_a_user_one_and_both_are_installs() {
    let home = Home::from_fixture("azahar-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = AzaharAdapter::new("azahar", host);
    assert_eq!(adapter.installs().len(), 1, "the user installation is gone");

    let metainfo = user_root
        .join(APP)
        .join("current/active/files/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create the user app");
    fs::write(
        metainfo.join("org.azahar_emu.Azahar.metainfo.xml"),
        "<releases><release version=\"2126.2\"/></releases>",
    )
    .expect("write the metainfo");

    let both = adapter.installs();

    assert_eq!(both.len(), 2);
    assert_eq!(both[0].version, version("2126.2"), "the user's first");
    assert_eq!(both[1].version, version("2127.1.1"));
    assert_eq!(both[0].files, both[1].files, "one config for both");
}

#[test]
fn a_native_install_is_found_on_the_path_with_its_version_from_the_text_of_its_binary() {
    let home = Home::from_fixture("azahar-native");
    let adapter = AzaharAdapter::new("azahar", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(installs[0].version, version("2127.1.1"));
    assert_eq!(
        installs[0].files["qt-config.ini"],
        home.path().join(".config/azahar-emu/qt-config.ini")
    );
    assert_eq!(
        data_of(&adapter),
        home.path().join(".local/share/azahar-emu")
    );

    fs::write(home.path().join("usr/bin/azahar"), b"no build name").expect("write the binary");
    assert_eq!(adapter.installs()[0].version, None);
}

#[test]
fn a_native_install_with_a_packaged_metainfo_is_told_by_it_and_not_by_another_apps() {
    let home = Home::from_fixture("azahar-native");
    let metainfo = home.path().join("usr/share/metainfo");
    fs::create_dir_all(&metainfo).expect("create the metainfo folder");
    for (name, version) in [
        ("org.azahar_emu.Azahar.metainfo.xml", "2126.2"),
        ("org.example.Calendar.metainfo.xml", "9.9.9"),
    ] {
        fs::write(
            metainfo.join(name),
            format!("<releases><release version=\"{version}\"/></releases>"),
        )
        .expect("write a metainfo");
    }
    let adapter = AzaharAdapter::new("azahar", native_host(&home));

    assert_eq!(adapter.installs()[0].version, version("2126.2"));
}

#[test]
fn an_absolute_xdg_config_home_moves_the_config_and_xdg_data_home_the_data_and_a_relative_one_is_ignored()
 {
    let home = Home::from_fixture("azahar-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: [
            ("XDG_CONFIG_HOME".to_owned(), value.into()),
            ("XDG_DATA_HOME".to_owned(), value.into()),
        ]
        .into(),
        ..native_host(&home)
    };

    let absolute = AzaharAdapter::new("azahar", host(&elsewhere.display().to_string()));
    assert_eq!(config_of(&absolute), elsewhere.join("azahar-emu"));
    assert_eq!(data_of(&absolute), elsewhere.join("azahar-emu"));

    let relative = AzaharAdapter::new("azahar", host("elsewhere"));
    assert_eq!(config_of(&relative), home.path().join(".config/azahar-emu"));
    assert_eq!(
        data_of(&relative),
        home.path().join(".local/share/azahar-emu")
    );
}

#[test]
fn the_flatpak_ignores_the_hosts_xdg_variables() {
    let home = Home::from_fixture("azahar-flatpak");
    let host = Host {
        env: [("XDG_CONFIG_HOME".to_owned(), "/elsewhere".into())].into(),
        ..Host::at(home.path())
    };

    assert_eq!(
        config_of(&AzaharAdapter::new("azahar", host)),
        home.path()
            .join(".var/app/org.azahar_emu.Azahar/config/azahar-emu"),
        "inside the sandbox, the app's own XDG dirs are all there is"
    );
}

#[test]
fn an_install_that_never_ran_has_files_that_are_not_there_and_nothing_is_created() {
    let home = Home::from_fixture("azahar-never-run");
    let (adapter, _) = appimage_adapter(&home, StandIn::new().azahar_release("2127.1.1"));
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();
    let opened = adapter.open(&installs[0], "qt-config.ini");

    assert_eq!(installs.len(), 1);
    let path = &installs[0].files["qt-config.ini"];
    assert_eq!(*path, home.path().join(".config/azahar-emu/qt-config.ini"));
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
fn a_machine_with_no_azahar_has_no_install() {
    let home = tempfile::tempdir().expect("temp dir");
    assert!(
        AzaharAdapter::new("azahar", Host::at(home.path()))
            .installs()
            .is_empty()
    );
}
