//! Where Ryubing's installs are and what each holds: the tarball EmuDeck unpacks, an AppImage, the
//! Flatpak (user and system) and a binary on `PATH`, from fixture homes, an injected
//! environment and a stand-in for the AppImage's own runtime.

mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use emukeep_core::adapters::version::{Version, VersionScheme};
use emukeep_core::adapters::{Adapter, AdapterError, Host, InstallKind, RyubingAdapter};
use support::appimage::StandIn;
use support::homes::Home;
use support::ryubing::{CONFIG, FLATPAK_CONFIG, GAME, appimage, binary, build, native, plain};

fn version(text: &str) -> Option<Version> {
    VersionScheme::Dotted.parse(text)
}

fn config_of(adapter: &RyubingAdapter) -> PathBuf {
    adapter.installs()[0].files["Config.json"].clone()
}

#[test]
fn the_tarball_is_an_install_whose_version_is_read_from_its_executable() {
    let home = Home::from_fixture("ryubing-tarball");

    let installs = plain(&home).installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Tarball);
    assert_eq!(installs[0].version, version("1.4.0"));
    assert_eq!(
        installs[0].files["Config.json"],
        home.path().join(CONFIG).join("Config.json")
    );
}

#[test]
fn an_appimage_of_any_case_is_an_install_whose_version_is_read_from_the_executable_inside_it() {
    for name in [
        "Ryujinx.AppImage",
        "ryujinx-1.4.15-x64.appimage",
        "RYUJINX.AppImage",
    ] {
        let home = Home::from_fixture("ryubing-appimage");
        fs::rename(
            home.path().join("Applications/Ryujinx.AppImage"),
            home.path().join("Applications").join(name),
        )
        .expect("rename");
        let (adapter, runtime) = appimage(&home, StandIn::new().ryubing_release("1.4.15+5716537"));

        let installs = adapter.installs();

        assert_eq!(installs.len(), 1, "{name}");
        assert_eq!(installs[0].kind, InstallKind::AppImage, "{name}");
        assert_eq!(installs[0].version, version("1.4.15"), "{name}");
        assert_eq!(
            installs[0].files["Config.json"],
            home.path().join(CONFIG).join("Config.json"),
            "{name}"
        );
        let patterns: Vec<String> = runtime.asked().into_iter().map(|(_, p)| p).collect();
        assert_eq!(patterns, ["usr/lib/Ryujinx"], "{name}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_or_holds_no_version_is_an_install_of_unknown_version() {
    for runtime in [
        StandIn::unrunnable(),
        StandIn::new().member("usr/lib/Ryujinx", b"\x7fELF no resource\0"),
    ] {
        let home = Home::from_fixture("ryubing-appimage");
        let (adapter, _) = appimage(&home, runtime);

        let installs = adapter.installs();

        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].version, None);
        assert!(installs[0].files.contains_key("Config.json"));
    }
}

#[test]
fn the_flatpak_keeps_its_config_under_var_app_and_has_its_version_from_the_metainfo() {
    let home = Home::from_fixture("ryubing-flatpak");

    let installs = plain(&home).installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(installs[0].version, version("1.3.3"));
    assert_eq!(
        installs[0].files["Config.json"],
        home.path().join(FLATPAK_CONFIG).join("Config.json")
    );
}

#[test]
fn a_system_flatpak_has_the_same_config_as_a_user_one() {
    let home = Home::from_fixture("ryubing-flatpak");
    let app = "app/io.github.ryubing.Ryujinx";
    let user_root = home.path().join(".local/share/flatpak");
    let system_root = home.path().join("var/lib/flatpak");
    fs::create_dir_all(system_root.join("app")).expect("create the system root");
    fs::rename(user_root.join(app), system_root.join(app)).expect("move the app");
    let adapter = RyubingAdapter::new(
        "ryubing",
        Host {
            flatpak_system: Some(system_root),
            ..Host::at(home.path())
        },
    );

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Flatpak);
    assert_eq!(installs[0].version, version("1.3.3"));
    assert_eq!(
        installs[0].files["Config.json"],
        home.path().join(FLATPAK_CONFIG).join("Config.json")
    );
}

#[test]
fn a_binary_on_path_is_a_native_install_under_either_name() {
    for name in ["ryujinx", "Ryujinx"] {
        let home = Home::from_fixture("ryubing-native");
        fs::rename(
            home.path().join("usr/bin/ryujinx"),
            home.path().join("usr/bin").join(name),
        )
        .expect("rename");

        let installs = native(&home).installs();

        assert_eq!(installs.len(), 1, "{name}");
        assert_eq!(installs[0].kind, InstallKind::Native, "{name}");
        assert_eq!(installs[0].version, version("1.4.0"), "{name}");
    }
}

#[test]
fn the_tarball_that_is_also_on_path_is_one_install() {
    let home = Home::from_fixture("ryubing-tarball");
    fs::create_dir_all(home.path().join("usr/bin")).expect("mkdir");
    symlink(
        home.path().join("Applications/publish/Ryujinx"),
        home.path().join("usr/bin/ryujinx"),
    )
    .expect("link");

    assert_eq!(native(&home).installs().len(), 1);
}

#[test]
fn xdg_config_home_moves_the_base_folder_and_a_relative_one_is_ignored() {
    let home = Home::from_fixture("ryubing-tarball");
    let moved = home.path().join("elsewhere");
    for (value, expected) in [
        (moved.display().to_string(), moved.join("Ryujinx")),
        ("relative/config".to_owned(), home.path().join(CONFIG)),
    ] {
        let adapter = RyubingAdapter::new(
            "ryubing",
            Host {
                flatpak_system: None,
                env: [("XDG_CONFIG_HOME".to_owned(), value.clone().into())].into(),
                ..Host::at(home.path())
            },
        );

        assert_eq!(config_of(&adapter), expected.join("Config.json"), "{value}");
    }
}

#[test]
fn a_portable_folder_beside_the_executable_replaces_the_base_folder() {
    let home = Home::from_fixture("ryubing-tarball");
    let portable = home.path().join("Applications/publish/portable");
    fs::create_dir_all(&portable).expect("mkdir");

    let adapter = plain(&home);

    assert_eq!(config_of(&adapter), portable.join("Config.json"));
    let game = adapter.installs()[0].clone();
    assert_eq!(
        adapter
            .game_file(&game, GAME, "Config.json")
            .expect("a path"),
        portable.join("games").join(GAME).join("Config.json")
    );
}

#[test]
fn a_config_json_beside_the_executable_is_the_global_config_and_games_stay_in_the_base_folder() {
    let home = Home::from_fixture("ryubing-tarball");
    let beside = home.path().join("Applications/publish/Config.json");
    fs::write(&beside, "{ \"version\": 73 }\n").expect("write");

    let adapter = plain(&home);

    assert_eq!(config_of(&adapter), beside);
    let install = adapter.installs()[0].clone();
    assert_eq!(
        adapter
            .game_file(&install, GAME, "Config.json")
            .expect("a path"),
        home.path()
            .join(CONFIG)
            .join("games")
            .join(GAME)
            .join("Config.json")
    );
}

#[test]
fn a_symlinked_games_folder_is_followed() {
    let home = Home::from_fixture("ryubing-tarball");
    let storage = home.path().join("storage/games");
    fs::create_dir_all(storage.parent().expect("a parent")).expect("mkdir");
    fs::rename(home.path().join(CONFIG).join("games"), &storage).expect("move");
    symlink(&storage, home.path().join(CONFIG).join("games")).expect("link");
    let adapter = plain(&home);
    let install = adapter.installs()[0].clone();

    let file = adapter
        .open_game(&install, GAME, "Config.json")
        .expect("opens");

    assert!(
        file.original.contains("\"res_scale\": 2"),
        "{}",
        file.original
    );
}

#[test]
fn an_install_that_never_ran_is_found_with_files_that_are_not_found_and_nothing_is_created() {
    let home = Home::from_fixture("ryubing-never-run");
    let adapter = plain(&home);
    let before = support::doctor::snapshot(home.path());

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].version, version("1.4.0"));
    let err = adapter
        .open(&installs[0], "Config.json")
        .err()
        .expect("not found");
    assert!(
        matches!(&err, AdapterError::NotFound { path, .. } if *path == home.path().join(CONFIG).join("Config.json")),
        "{err:?}"
    );
    assert_eq!(support::doctor::snapshot(home.path()), before);
}

#[test]
fn an_executable_without_a_version_resource_is_an_install_of_unknown_version() {
    let home = Home::from_fixture("ryubing-tarball");
    fs::write(
        home.path().join("Applications/publish/Ryujinx"),
        b"\x7fELF no resource",
    )
    .expect("write");

    let installs = plain(&home).installs();

    assert_eq!(installs[0].version, None);
    assert!(installs[0].files.contains_key("Config.json"));
}

#[test]
fn a_build_names_its_version_by_the_resource_of_its_own_assembly_only() {
    let home = Home::from_fixture("ryubing-tarball");
    for (resource, expected) in [("1.3.3+e2143d4", "1.3.3"), ("1.4.15+5716537", "1.4.15")] {
        build(&home, resource);
        assert_eq!(plain(&home).installs()[0].version, version(expected));
    }
    assert!(binary("1.4.0+x").len() > 100);
}
