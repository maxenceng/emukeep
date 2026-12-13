//! Per-game files: DuckStation's `gamesettings/<SERIAL>.ini`, in the folder `settings.ini
//! [Folders]` names or the default one.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, AdapterError, DuckstationAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::homes::Home;

const FILE: &str = "GameSettings.ini";
/// The game of the fixture homes, whose settings file exists.
const GAME: &str = "SLUS-00594";

fn native(home: &Home) -> DuckstationAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    DuckstationAdapter::new("duckstation", host)
}

fn game_path(adapter: &DuckstationAdapter, game: &str) -> PathBuf {
    let install = &adapter.installs()[0];
    adapter.game_file(install, game, FILE).expect("a game file")
}

/// Replaces the line `GameSettings = gamesettings` of the fixture's `[Folders]`.
fn with_game_folder(home: &Home, line: &str) {
    let ini = home.path().join(".local/share/duckstation/settings.ini");
    let text = fs::read_to_string(&ini).expect("read the ini");
    assert!(text.contains("GameSettings = gamesettings\n"));
    fs::write(ini, text.replace("GameSettings = gamesettings\n", line)).expect("write the ini");
}

#[test]
fn a_games_file_is_in_the_gamesettings_folder_of_each_layout() {
    let flatpak = Home::from_fixture("duckstation-flatpak");
    assert_eq!(
        game_path(
            &DuckstationAdapter::new("duckstation", Host::at(flatpak.path())),
            GAME
        ),
        flatpak.path().join(
            ".var/app/org.duckstation.DuckStation/config/duckstation/gamesettings/SLUS-00594.ini"
        )
    );
    let native_home = Home::from_fixture("duckstation-native");
    assert_eq!(
        game_path(&native(&native_home), GAME),
        native_home
            .path()
            .join(".local/share/duckstation/gamesettings/SLUS-00594.ini")
    );
}

#[test]
fn a_moved_gamesettings_folder_is_followed_relative_to_the_data_root_or_absolute() {
    let relative = Home::from_fixture("duckstation-native");
    with_game_folder(&relative, "GameSettings = per-game\n");
    assert_eq!(
        game_path(&native(&relative), GAME),
        relative
            .path()
            .join(".local/share/duckstation/per-game/SLUS-00594.ini")
    );

    let absolute = Home::from_fixture("duckstation-native");
    let elsewhere = absolute.path().join("elsewhere");
    with_game_folder(
        &absolute,
        &format!("GameSettings = {}\n", elsewhere.display()),
    );
    assert_eq!(
        game_path(&native(&absolute), GAME),
        elsewhere.join("SLUS-00594.ini")
    );
}

#[test]
fn an_empty_or_missing_gamesettings_key_means_the_default_folder() {
    let default = |home: &Home| {
        home.path()
            .join(".local/share/duckstation/gamesettings/SLUS-00594.ini")
    };
    for line in ["GameSettings =\n", "GameSettings = \n", ""] {
        let home = Home::from_fixture("duckstation-native");
        with_game_folder(&home, line);
        assert_eq!(game_path(&native(&home), GAME), default(&home), "{line:?}");
    }
}

#[test]
fn folder_names_are_read_as_duckstation_reads_them_with_their_case_quotes_and_comments() {
    let home = Home::from_fixture("duckstation-native");
    let root = home.path().join(".local/share/duckstation");

    // DuckStation compares section and key names as they are written.
    with_game_folder(&home, "gamesettings = lower\n");
    assert_eq!(
        game_path(&native(&home), GAME),
        root.join("gamesettings/SLUS-00594.ini")
    );

    let quoted = Home::from_fixture("duckstation-native");
    with_game_folder(&quoted, "GameSettings = \"my # games\"\n");
    assert_eq!(
        game_path(&native(&quoted), GAME),
        quoted
            .path()
            .join(".local/share/duckstation/my # games/SLUS-00594.ini")
    );

    let commented = Home::from_fixture("duckstation-native");
    with_game_folder(&commented, "GameSettings = per-game # mine\n");
    assert_eq!(
        game_path(&native(&commented), GAME),
        commented
            .path()
            .join(".local/share/duckstation/per-game/SLUS-00594.ini")
    );
}

fn gpu(key: &str) -> NativeKey {
    NativeKey::new(FILE, Some("GPU"), key)
}

#[test]
fn a_games_file_that_does_not_exist_is_created_holding_only_what_the_entry_writes() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let game = "SCUS-94900";
    let path = game_path(&adapter, game);
    assert!(!path.exists());

    let mut open = adapter.open_game(install, game, FILE).expect("opened");
    assert!(!path.exists(), "opening creates nothing");
    open.codec
        .set(&gpu("ResolutionScale"), &Value::Integer(4))
        .expect("set");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("created"),
        "[GPU]\nResolutionScale = 4\n"
    );
}

#[test]
fn a_games_file_that_exists_keeps_everything_else() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, GAME);
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, GAME, FILE).expect("opened");
    assert!(!open.changed());
    open.codec
        .set(&gpu("PGXPEnable"), &Value::Boolean(true))
        .expect("set");
    open.save().expect("saved");

    let after = fs::read_to_string(&path).expect("read");
    assert!(after.contains("PGXPEnable = true"), "{after}");
    for line in before.lines() {
        assert!(after.contains(line), "{line:?} is gone from {after}");
    }
}

#[test]
fn a_game_id_that_is_not_a_serial_names_no_file() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    for id in [
        "SLUS00594",
        "slus-00594",
        "HASH-0123456789ABCDEF",
        "LSP-0123456789ABCDEF",
        "../SLUS-00594",
        "SLUS-00594/../x",
    ] {
        assert!(adapter.game_file(install, id, FILE).is_err(), "{id}");
        assert!(adapter.open_game(install, id, FILE).is_err(), "{id}");
    }
}

#[test]
fn only_the_games_settings_are_a_per_game_file() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    assert!(adapter.game_file(install, GAME, "settings.ini").is_err());
    assert!(adapter.open_game(install, GAME, "settings.ini").is_err());
}

#[test]
fn a_settings_ini_that_cannot_be_read_is_an_error_reading_it_and_not_a_thing_not_done() {
    let home = Home::from_fixture("duckstation-native");
    let ini = home.path().join(".local/share/duckstation/settings.ini");
    fs::remove_file(&ini).expect("remove the ini");
    fs::create_dir(&ini).expect("a folder where the ini was");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    match adapter.open_game(install, GAME, FILE) {
        Err(AdapterError::Io { path, .. }) => assert_eq!(path, ini),
        other => panic!("{:?}", other.map(|file| file.path)),
    }
    let refused = adapter.game_file(install, GAME, FILE).expect_err("no file");
    assert!(refused.what.contains("settings.ini"), "{refused}");
}
