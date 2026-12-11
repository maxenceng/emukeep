//! Per-game files: Dolphin's user `GameSettings/<ID>.ini`, named by the 6-character Game ID.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, DolphinAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::homes::Home;

const FILE: &str = "GameSettings.ini";

fn native(home: &Home) -> DolphinAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    DolphinAdapter::new("dolphin", host)
}

fn game_path(adapter: &DolphinAdapter, game: &str) -> std::path::PathBuf {
    let install = &adapter.installs()[0];
    adapter.game_file(install, game, FILE).expect("a game file")
}

#[test]
fn a_games_file_is_in_the_user_game_settings_of_each_layout() {
    let flatpak = Home::from_fixture("dolphin-flatpak");
    assert_eq!(
        game_path(
            &DolphinAdapter::new("dolphin", Host::at(flatpak.path())),
            "GALE01"
        ),
        flatpak
            .path()
            .join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/GameSettings/GALE01.ini"),
        "the data dir, not the config dir"
    );
    let xdg = Home::from_fixture("dolphin-native");
    assert_eq!(
        game_path(&native(&xdg), "GALE01"),
        xdg.path()
            .join(".local/share/dolphin-emu/GameSettings/GALE01.ini")
    );
    let legacy = Home::from_fixture("dolphin-legacy");
    assert_eq!(
        game_path(&native(&legacy), "GALE01"),
        legacy.path().join(".dolphin-emu/GameSettings/GALE01.ini")
    );
}

fn video(key: &str) -> NativeKey {
    NativeKey::new(FILE, Some("Video_Settings"), key)
}

#[test]
fn a_games_file_that_does_not_exist_is_created_holding_only_what_the_entry_writes() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, "GM4E01");
    assert!(!path.exists());

    let mut open = adapter.open_game(install, "GM4E01", FILE).expect("opened");
    assert!(!path.exists(), "opening creates nothing");
    open.codec
        .set(&video("InternalResolution"), &Value::Integer(4))
        .expect("set");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("created"),
        "[Video_Settings]\nInternalResolution = 4\n"
    );
}

#[test]
fn a_games_file_that_exists_keeps_everything_else() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, "GALE01");
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, "GALE01", FILE).expect("opened");
    assert!(!open.changed());
    open.codec
        .set(&video("InternalResolution"), &Value::Integer(4))
        .expect("set");
    open.save().expect("saved");

    let after = fs::read_to_string(&path).expect("read");
    assert!(after.starts_with(&before.trim_end().to_owned()), "{after}");
    assert!(after.contains("InternalResolution = 4"));
}

#[test]
fn a_game_id_that_is_not_a_game_id_names_no_file() {
    let home = Home::from_fixture("dolphin-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    for id in ["GAL", "GALE01r2", "../GALE01"] {
        assert!(adapter.game_file(install, id, FILE).is_err(), "{id}");
        assert!(adapter.open_game(install, id, FILE).is_err(), "{id}");
    }
}
