//! Per-game files: PCSX2's `gamesettings/<SERIAL>_<CRC>.ini`, in the folder `PCSX2.ini [Folders]`
//! names or the default one.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{Adapter, Host, Pcsx2Adapter};
use emukeep_core::intent::{NativeKey, Value};
use support::homes::Home;

const FILE: &str = "GameSettings.ini";
const GAME: &str = "SLUS-21269_28703748";

fn native(home: &Home) -> Pcsx2Adapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    Pcsx2Adapter::new("pcsx2", host)
}

fn game_path(adapter: &Pcsx2Adapter, game: &str) -> PathBuf {
    let install = &adapter.installs()[0];
    adapter.game_file(install, game, FILE).expect("a game file")
}

#[test]
fn a_games_file_is_in_the_gamesettings_folder_of_each_layout() {
    let flatpak = Home::from_fixture("pcsx2-flatpak");
    assert_eq!(
        game_path(&Pcsx2Adapter::new("pcsx2", Host::at(flatpak.path())), GAME),
        flatpak
            .path()
            .join(".var/app/net.pcsx2.PCSX2/config/PCSX2/gamesettings/SLUS-21269_28703748.ini")
    );
    let native_home = Home::from_fixture("pcsx2-native");
    assert_eq!(
        game_path(&native(&native_home), GAME),
        native_home
            .path()
            .join(".config/PCSX2/gamesettings/SLUS-21269_28703748.ini")
    );
}

#[test]
fn a_moved_gamesettings_folder_is_followed_relative_to_the_data_root_or_absolute() {
    let relative = Home::from_fixture("pcsx2-native");
    let ini = relative.path().join(".config/PCSX2/inis/PCSX2.ini");
    let text = fs::read_to_string(&ini).expect("read the ini");
    // The fixture's [Folders] has no GameSettings key; PCSX2 reads a key from where it finds it.
    fs::write(
        &ini,
        text.replace(
            "Cheats = cheats\n",
            "Cheats = cheats\nGameSettings = per-game\n",
        ),
    )
    .expect("write the ini");
    assert_eq!(
        game_path(&native(&relative), GAME),
        relative
            .path()
            .join(".config/PCSX2/per-game/SLUS-21269_28703748.ini")
    );

    let absolute = Home::from_fixture("pcsx2-native");
    let elsewhere = absolute.path().join("elsewhere");
    let ini = absolute.path().join(".config/PCSX2/inis/PCSX2.ini");
    let text = fs::read_to_string(&ini).expect("read the ini");
    fs::write(
        &ini,
        text.replace(
            "Cheats = cheats\n",
            &format!("Cheats = cheats\nGameSettings = {}\n", elsewhere.display()),
        ),
    )
    .expect("write the ini");
    assert_eq!(
        game_path(&native(&absolute), GAME),
        elsewhere.join("SLUS-21269_28703748.ini")
    );
}

fn gs(key: &str) -> NativeKey {
    NativeKey::new(FILE, Some("EmuCore/GS"), key)
}

#[test]
fn a_games_file_that_does_not_exist_is_created_holding_only_what_the_entry_writes() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let game = "SCUS-97113_6F8545DB";
    let path = game_path(&adapter, game);
    assert!(!path.exists());

    let mut open = adapter.open_game(install, game, FILE).expect("opened");
    assert!(!path.exists(), "opening creates nothing");
    open.codec
        .set(&gs("upscale_multiplier"), &Value::Integer(4))
        .expect("set");
    open.save().expect("saved");

    assert_eq!(
        fs::read_to_string(&path).expect("created"),
        "[EmuCore/GS]\nupscale_multiplier = 4\n"
    );
}

#[test]
fn a_games_file_that_exists_keeps_everything_else() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = game_path(&adapter, GAME);
    let before = fs::read_to_string(&path).expect("the fixture");

    let mut open = adapter.open_game(install, GAME, FILE).expect("opened");
    assert!(!open.changed());
    open.codec
        .set(&gs("AspectRatio"), &Value::String("16:9".into()))
        .expect("set");
    open.save().expect("saved");

    let after = fs::read_to_string(&path).expect("read");
    assert!(after.starts_with(&before), "{after}");
    assert!(after.contains("AspectRatio = 16:9"));
}

#[test]
fn a_game_id_that_is_not_a_game_id_names_no_file() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    for id in [
        "SLUS-21269",
        "28703748",
        "SLUS-21269_6f8545db",
        "../SLUS-21269_28703748",
    ] {
        assert!(adapter.game_file(install, id, FILE).is_err(), "{id}");
        assert!(adapter.open_game(install, id, FILE).is_err(), "{id}");
    }
}

#[test]
fn only_the_games_settings_are_a_per_game_file() {
    let home = Home::from_fixture("pcsx2-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    assert!(adapter.game_file(install, GAME, "PCSX2.ini").is_err());
}
