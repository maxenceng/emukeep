//! Per-game files: Azahar's `custom/<TITLEID>.ini`, which it reads for a setting only when the
//! game's own `key\use_global` is false.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, AzaharAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::homes::Home;

const FILE: &str = "custom.ini";
const GAME: &str = "0004000000033500";

fn native(home: &Home) -> AzaharAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    AzaharAdapter::new("azahar", host)
}

fn game_path(adapter: &AzaharAdapter, game: &str) -> PathBuf {
    let install = &adapter.installs()[0];
    adapter.game_file(install, game, FILE).expect("a game file")
}

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new(FILE, Some(section), key)
}

#[test]
fn a_games_file_is_in_the_custom_folder_of_each_layout() {
    let flatpak = Home::from_fixture("azahar-flatpak");
    assert_eq!(
        game_path(
            &AzaharAdapter::new("azahar", Host::at(flatpak.path())),
            GAME
        ),
        flatpak
            .path()
            .join(".var/app/org.azahar_emu.Azahar/config/azahar-emu/custom/0004000000033500.ini")
    );
    let native_home = Home::from_fixture("azahar-native");
    assert_eq!(
        game_path(&native(&native_home), GAME),
        native_home
            .path()
            .join(".config/azahar-emu/custom/0004000000033500.ini")
    );
}

#[test]
fn a_games_file_that_does_not_exist_is_created_holding_only_what_the_entries_write() {
    let home = Home::from_fixture("azahar-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let game = "00040000001B5000";
    let path = game_path(&adapter, game);
    assert!(!path.exists());

    let mut open = adapter.open_game(install, game, FILE).expect("opened");
    assert!(!path.exists(), "opening creates nothing");
    open.codec
        .set(&key("Renderer", "resolution_factor"), &Value::Integer(3))
        .expect("set");
    open.save().expect("saved");

    let text = fs::read_to_string(&path).expect("created");
    assert_eq!(
        text,
        "[Renderer]\nresolution_factor\\use_global=false\nresolution_factor\\default=false\nresolution_factor=3\n"
    );
    assert_eq!(
        open.codec
            .get(&key("Renderer", "resolution_factor"))
            .expect("read"),
        Some(Value::Integer(3))
    );
}

#[test]
fn an_entry_gives_the_game_its_own_value_and_keeps_the_rest_of_the_file() {
    let home = Home::from_fixture("azahar-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, GAME);
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, GAME, FILE).expect("opened");
    assert!(!open.changed());
    open.codec
        .set(&key("Layout", "layout_option"), &Value::Integer(5))
        .expect("set");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        before.replace(
            "layout_option\\use_global=true\n",
            "layout_option\\use_global=false\nlayout_option\\default=false\nlayout_option=5\n"
        )
    );
}

#[test]
fn an_unset_gives_the_setting_back_to_the_global_value() {
    let home = Home::from_fixture("azahar-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, GAME);
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, GAME, FILE).expect("opened");
    open.codec
        .unset(&key("Renderer", "resolution_factor"))
        .expect("unset");
    open.codec
        .unset(&key("Renderer", "texture_filter"))
        .expect("unset");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        before.replace(
            "resolution_factor\\use_global=false\nresolution_factor=@Variant(\\0\\0\\0\\x84\\0\\0\\0\\0\\0\\0\\0\\x4)\n",
            "resolution_factor\\use_global=true\n"
        ),
        "texture_filter already follows the global value and is not touched"
    );
}

#[test]
fn a_file_that_is_not_the_custom_one_and_an_id_that_is_not_a_title_id_are_unsupported() {
    let home = Home::from_fixture("azahar-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];

    assert!(
        adapter
            .game_file(install, GAME, "GameSettings.ini")
            .is_err()
    );
    for id in ["0004000000033500a", "0004000e00033500", "0004000E00033500"] {
        assert!(adapter.game_file(install, id, FILE).is_err(), "{id}");
    }
}
