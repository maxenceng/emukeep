//! Per-game files: Eden's `custom/<TITLEID>.ini`, written the way Eden writes it.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, EdenAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::homes::Home;

const FILE: &str = "custom.ini";
const GAME: &str = "01007300020FA000";

fn native(home: &Home) -> EdenAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    EdenAdapter::new("eden", host)
}

fn game_path(adapter: &EdenAdapter, game: &str) -> PathBuf {
    let install = &adapter.installs()[0];
    adapter.game_file(install, game, FILE).expect("a game file")
}

fn renderer(key: &str) -> NativeKey {
    NativeKey::new(FILE, Some("Renderer"), key)
}

#[test]
fn a_games_file_is_in_the_custom_folder_of_each_layout() {
    let flatpak = Home::from_fixture("eden-flatpak");
    assert_eq!(
        game_path(&EdenAdapter::new("eden", Host::at(flatpak.path())), GAME),
        flatpak
            .path()
            .join(".var/app/dev.eden_emu.eden/config/eden/custom/01007300020FA000.ini")
    );
    let native_home = Home::from_fixture("eden-native");
    assert_eq!(
        game_path(&native(&native_home), GAME),
        native_home
            .path()
            .join(".config/eden/custom/01007300020FA000.ini")
    );
}

#[test]
fn a_games_file_that_does_not_exist_is_created_holding_only_what_the_entries_write() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let game = "0100000000010000";
    let path = game_path(&adapter, game);
    assert!(!path.exists());

    let mut open = adapter.open_game(install, game, FILE).expect("opened");
    assert!(!path.exists(), "opening creates nothing");
    open.codec
        .set(&renderer("resolution_setup"), &Value::Integer(7))
        .expect("set");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("created"),
        "[Renderer]\nresolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=7\n"
    );
}

#[test]
fn an_entry_writes_use_global_default_and_the_value_and_keeps_the_rest_of_the_file() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, GAME);
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, GAME, FILE).expect("opened");
    assert!(!open.changed());
    open.codec
        .set(&renderer("aspect_ratio"), &Value::Integer(2))
        .expect("set");
    open.save().expect("saved");

    let after = fs::read_to_string(&path).expect("read");
    assert_eq!(
        after,
        before.replace(
            "aspect_ratio\\use_global=true\n",
            "aspect_ratio\\use_global=false\naspect_ratio\\default=false\naspect_ratio=2\n"
        )
    );
}

#[test]
fn an_unset_goes_back_to_the_global_value_and_leaves_use_global_true_alone() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, GAME);
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, GAME, FILE).expect("opened");
    open.codec
        .unset(&renderer("resolution_setup"))
        .expect("unset");
    open.codec.unset(&renderer("use_vsync")).expect("unset");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        before.replace(
            "resolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=6\n",
            "resolution_setup\\use_global=true\n"
        ),
        "use_vsync already follows the global value and is not touched"
    );
}

#[test]
fn a_title_id_that_is_not_a_base_id_names_no_file() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    for id in [
        "01007300020fa000",
        "01007300020FA00",
        "01007300020FA800",
        "01007300020FB001",
        "../01007300020FA000",
    ] {
        assert!(adapter.game_file(install, id, FILE).is_err(), "{id}");
        assert!(adapter.open_game(install, id, FILE).is_err(), "{id}");
    }
}

#[test]
fn only_custom_ini_is_a_per_game_file() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    assert!(adapter.game_file(install, GAME, "qt-config.ini").is_err());
}
