//! Where Dolphin's installs are and what each holds: the Flatpak (user and system), a native
//! install and the user dir it resolves, from fixture homes and an injected environment.

mod support;

use emukeep_core::adapters::version::dolphin;
use std::fs;

use emukeep_core::adapters::{Adapter, DolphinAdapter, Host, InstallKind, Installation};
use support::homes::Home;

const APP: &str = "app/org.DolphinEmu.dolphin-emu";

#[test]
fn the_user_flatpak_is_an_install_with_its_version_and_its_files_under_var_app() {
    let home = Home::from_fixture("dolphin-flatpak");
    let adapter = DolphinAdapter::new("dolphin", Host::at(home.path()));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    let install = &installs[0];
    assert_eq!(install.kind, InstallKind::Flatpak);
    assert_eq!(
        install.version,
        dolphin().expect("the shipped tables").version("2609b")
    );
    let config = home
        .path()
        .join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu");
    for file in ["Dolphin.ini", "GFX.ini", "GCPadNew.ini", "WiimoteNew.ini"] {
        assert_eq!(install.files[file], config.join(file), "{file}");
    }
}

const COMMIT: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";

#[test]
fn a_flatpak_install_records_the_installation_it_is_in_and_the_commit_and_runtime_it_runs() {
    let home = Home::from_fixture("dolphin-flatpak");
    home.deploy_flatpak(
        "org.DolphinEmu.dolphin-emu",
        "stable",
        COMMIT,
        "[Application]\nname=org.DolphinEmu.dolphin-emu\nruntime=org.kde.Platform/x86_64/6.11\ncommand=dolphin-emu-wrapper\n",
    );
    let adapter = DolphinAdapter::new("dolphin", Host::at(home.path()));

    let installs = adapter.installs();

    let deployment = installs[0].deployment().expect("a Flatpak install");
    assert_eq!(deployment.installation, Installation::User);
    assert_eq!(deployment.root, home.path().join(".local/share/flatpak"));
    let deployed = deployment.deployed.as_ref().expect("a deployed ref");
    assert_eq!(deployed.arch, "x86_64");
    assert_eq!(deployed.branch, "stable");
    assert_eq!(deployed.commit, COMMIT);
    assert_eq!(
        deployment.runtime.as_deref(),
        Some("org.kde.Platform/x86_64/6.11")
    );
}

#[test]
fn a_system_flatpak_is_recorded_as_the_system_installation() {
    let home = Home::from_fixture("dolphin-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root.clone()),
        ..Host::at(home.path())
    };

    let installs = DolphinAdapter::new("dolphin", host).installs();

    let deployment = installs[0].deployment().expect("a Flatpak install");
    assert_eq!(deployment.installation, Installation::System);
    assert_eq!(deployment.root, system_root);
}

#[test]
fn a_deployment_whose_active_is_no_link_to_a_commit_has_no_ref() {
    let home = Home::from_fixture("dolphin-flatpak");

    let installs = DolphinAdapter::new("dolphin", Host::at(home.path())).installs();

    let deployment = installs[0].deployment().expect("a Flatpak install");
    assert_eq!(deployment.installation, Installation::User);
    assert_eq!(deployment.deployed, None);
}

#[test]
fn with_a_flatpak_and_a_native_install_the_one_launch_starts_is_the_flatpak() {
    let home = Home::from_fixture("dolphin-flatpak");
    let bin = home.path().join("usr/bin");
    fs::create_dir_all(&bin).expect("mkdir");
    fs::write(bin.join("dolphin-emu"), b"\x7fELF").expect("write");
    let host = Host {
        path: vec![bin],
        ..Host::at(home.path())
    };
    let adapter = DolphinAdapter::new("dolphin", host);

    let launched = adapter.launched().expect("an install to start");

    assert_eq!(adapter.installs().len(), 2);
    assert_eq!(launched.kind, InstallKind::Flatpak);
}

#[test]
fn a_native_install_has_no_deployment() {
    let home = Home::from_fixture("dolphin-native");
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };

    let installs = DolphinAdapter::new("dolphin", host).installs();

    assert_eq!(installs[0].kind, InstallKind::Native);
    assert!(installs[0].deployment().is_none());
}

#[test]
fn a_system_flatpak_has_the_same_user_dir_as_a_user_one_and_both_are_installs() {
    let home = Home::from_fixture("dolphin-flatpak");
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    // The system installation is a copy of the user one, at an older version.
    fs::rename(user_root.join(APP), system_root.join(APP)).expect("move the app");
    let host = Host {
        flatpak_system: Some(system_root),
        ..Host::at(home.path())
    };
    let adapter = DolphinAdapter::new("dolphin", host.clone());

    let only_system = adapter.installs();
    assert_eq!(only_system.len(), 1, "the user installation is gone");
    assert_eq!(only_system[0].kind, InstallKind::Flatpak);

    let user_app = user_root
        .join(APP)
        .join("current/active/files/share/metainfo");
    fs::create_dir_all(&user_app).expect("create the user app");
    fs::write(
        user_app.join("org.DolphinEmu.dolphin-emu.metainfo.xml"),
        "<releases><release version=\"2606\"/></releases>",
    )
    .expect("write the metainfo");
    let both = adapter.installs();
    assert_eq!(both.len(), 2);
    assert_eq!(
        both[0].version,
        dolphin().expect("the shipped tables").version("2606"),
        "the user's first"
    );
    assert_eq!(
        both[1].version,
        dolphin().expect("the shipped tables").version("2609b")
    );
    assert_eq!(both[0].files, both[1].files, "one user dir for both");
}

/// A machine whose `PATH` is the fixture home's `usr/bin`, where a native Dolphin is.
fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

#[test]
fn a_native_install_is_found_on_the_path_with_its_version_from_the_metainfo_beside_it() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = DolphinAdapter::new("dolphin", native_host(&home));

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Native);
    assert_eq!(
        installs[0].version,
        dolphin().expect("the shipped tables").version("2603a")
    );
    assert_eq!(
        installs[0].files["GFX.ini"],
        home.path().join(".config/dolphin-emu/GFX.ini"),
        "the XDG config dir"
    );
}

fn config_of(adapter: &DolphinAdapter) -> std::path::PathBuf {
    let installs = adapter.installs();
    installs[0].files["Dolphin.ini"]
        .parent()
        .expect("a config dir")
        .to_owned()
}

#[test]
fn an_absolute_xdg_config_home_moves_the_config_dir_and_a_relative_one_is_ignored() {
    let home = Home::from_fixture("dolphin-native");
    let elsewhere = home.path().join("elsewhere");
    let host = |value: &str| Host {
        env: [("XDG_CONFIG_HOME".to_owned(), value.into())].into(),
        ..native_host(&home)
    };

    let absolute = DolphinAdapter::new("dolphin", host(&elsewhere.display().to_string()));
    assert_eq!(config_of(&absolute), elsewhere.join("dolphin-emu"));

    let relative = DolphinAdapter::new("dolphin", host("elsewhere"));
    assert_eq!(
        config_of(&relative),
        home.path().join(".config/dolphin-emu")
    );
}

#[test]
fn a_legacy_dolphin_emu_dir_wins_over_the_xdg_dirs_when_it_exists() {
    let home = Home::from_fixture("dolphin-legacy");
    let adapter = DolphinAdapter::new("dolphin", native_host(&home));

    assert_eq!(config_of(&adapter), home.path().join(".dolphin-emu/Config"));
    let installs = adapter.installs();
    assert_eq!(installs[0].version, None, "no metainfo beside this binary");
}

#[test]
fn the_userpath_variable_wins_over_a_legacy_dir() {
    let home = Home::from_fixture("dolphin-userpath");
    fs::create_dir(home.path().join(".dolphin-emu")).expect("create a legacy dir");
    let host = Host {
        env: [(
            "DOLPHIN_EMU_USERPATH".to_owned(),
            home.path().join("userdir").into(),
        )]
        .into(),
        ..native_host(&home)
    };
    let adapter = DolphinAdapter::new("dolphin", host);

    assert_eq!(config_of(&adapter), home.path().join("userdir/Config"));
}

#[test]
fn the_flatpak_ignores_a_legacy_dir_and_the_hosts_variables() {
    let home = Home::from_fixture("dolphin-flatpak");
    fs::create_dir(home.path().join(".dolphin-emu")).expect("create a legacy dir");
    let host = Host {
        env: [
            ("DOLPHIN_EMU_USERPATH".to_owned(), "/elsewhere".into()),
            ("XDG_CONFIG_HOME".to_owned(), "/elsewhere".into()),
        ]
        .into(),
        ..Host::at(home.path())
    };
    let adapter = DolphinAdapter::new("dolphin", host);

    assert_eq!(
        config_of(&adapter),
        home.path()
            .join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu"),
        "inside the sandbox, the app's own XDG dirs are all there is"
    );
}

#[test]
fn an_install_that_never_ran_has_a_config_dir_that_is_not_there_and_nothing_is_created() {
    let home = Home::from_fixture("dolphin-never-run");
    let adapter = DolphinAdapter::new("dolphin", native_host(&home));
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    let path = &installs[0].files["GFX.ini"];
    assert_eq!(*path, home.path().join(".config/dolphin-emu/GFX.ini"));
    assert!(!path.exists());
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn a_machine_with_no_dolphin_has_no_install() {
    let home = tempfile::tempdir().expect("temp dir");
    let adapter = DolphinAdapter::new("dolphin", Host::at(home.path()));
    assert!(adapter.installs().is_empty());
}
