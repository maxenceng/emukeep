//! Staging the intent's native entries for a probe: opened from the user's files, edited in memory
//! with the installed version's words, and never saved. What `check-update` copies to its scratch.

mod support;

use std::fs;

use emukeep_core::adapters::{Adapter, EdenAdapter, Host, stage_for_probe};
use emukeep_core::intent::{NativeEntry, NativeKey, Place, Scope, Setting, Value};
use support::homes::Home;

const GAME: &str = "01007300020FA000";

fn native(home: &Home) -> EdenAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    EdenAdapter::new("eden", host)
}

fn entry(scope: Scope, file: &str, section: &str, key: &str, setting: Setting) -> NativeEntry {
    NativeEntry {
        target: "eden".to_owned(),
        scope,
        key: NativeKey::new(file, Some(section), key),
        setting,
        at: Place {
            file: "emulators/eden.toml".into(),
            line: 1,
        },
    }
}

fn game() -> Scope {
    Scope::Game {
        id: GAME.to_owned(),
        label: None,
    }
}

#[test]
fn a_global_entry_is_staged_in_its_file_in_memory_and_nothing_is_written() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let path = install.files["qt-config.ini"].clone();
    let before = fs::read(&path).expect("the fixture");
    let wanted = entry(
        Scope::Global,
        "qt-config.ini",
        "Renderer",
        "resolution_setup",
        Setting::Set(Value::Integer(3)),
    );

    let staged = stage_for_probe(&adapter, install, &[&wanted]).expect("staged");

    assert_eq!(
        fs::read(&path).expect("read"),
        before,
        "the user's file is untouched"
    );
    let file = staged
        .files
        .iter()
        .find(|file| file.open.path == path)
        .expect("the config is staged");
    assert!(file.open.changed());
    assert_eq!(
        file.open.codec.get(&wanted.key).expect("reads"),
        Some(Value::Integer(3))
    );
    assert_eq!(staged.entries.len(), 1);
    assert_eq!(staged.entries[0].entry, wanted);
}

#[test]
fn an_entry_already_held_is_staged_unchanged_and_still_judged() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let held = entry(
        Scope::Global,
        "qt-config.ini",
        "Renderer",
        "resolution_setup",
        Setting::Set(Value::Integer(6)),
    );

    let staged = stage_for_probe(&adapter, install, &[&held]).expect("staged");

    assert!(!staged.files[0].open.changed(), "the file already holds it");
    assert_eq!(
        staged.entries.len(),
        1,
        "an entry that needs no write is still judged"
    );
}

#[test]
fn a_games_entry_is_staged_in_the_games_own_file() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let own = entry(
        game(),
        "custom.ini",
        "Renderer",
        "aspect_ratio",
        Setting::Set(Value::Integer(2)),
    );

    let staged = stage_for_probe(&adapter, install, &[&own]).expect("staged");

    let path = adapter
        .game_file(install, GAME, "custom.ini")
        .expect("a game file");
    let file = staged
        .files
        .iter()
        .find(|file| file.open.path == path)
        .expect("the game's file is staged");
    assert!(file.open.changed());
    assert_eq!(staged.entries[0].file, "custom.ini");
    assert_eq!(staged.entries[0].game.as_deref(), Some(GAME));
}

#[test]
fn an_entry_of_a_profile_is_not_staged() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    let profiled = entry(
        Scope::Profile("deck".into()),
        "qt-config.ini",
        "Renderer",
        "resolution_setup",
        Setting::Set(Value::Integer(3)),
    );

    let staged = stage_for_probe(&adapter, install, &[&profiled]).expect("staged");

    assert!(staged.entries.is_empty());
    assert!(staged.files.is_empty());
}

#[test]
fn a_config_that_is_not_there_refuses_naming_the_file() {
    let home = Home::from_fixture("eden-native");
    let adapter = native(&home);
    let install = &adapter.installs()[0];
    fs::remove_file(&install.files["qt-config.ini"]).expect("remove");
    let wanted = entry(
        Scope::Global,
        "qt-config.ini",
        "Renderer",
        "resolution_setup",
        Setting::Set(Value::Integer(3)),
    );

    let Err(reason) = stage_for_probe(&adapter, install, &[&wanted]) else {
        panic!("refused");
    };

    assert!(reason.contains("qt-config.ini"), "{reason}");
}

#[test]
fn a_core_wide_option_is_given_to_the_folder_file_too_as_apply_writes_it_and_judged_once() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = support::retroarch::native(&home);
    let install = &adapter.installs()[0];
    let option = |file: &str, value: &str| NativeEntry {
        target: "retroarch".to_owned(),
        scope: Scope::Global,
        key: NativeKey::new(file, None, "reicast_internal_resolution"),
        setting: Setting::Set(Value::String(value.to_owned())),
        at: Place {
            file: "emulators/retroarch.toml".into(),
            line: 1,
        },
    };
    let core = option("Flycast.opt", "1920x1440");
    let folder = NativeEntry {
        key: NativeKey::new("Flycast/Dreamcast Racing.opt", None, "reicast_texupscale"),
        setting: Setting::Set(Value::String("2".to_owned())),
        ..option("Flycast/Dreamcast Racing.opt", "")
    };

    let staged = stage_for_probe(&adapter, install, &[&core, &folder]).expect("staged");

    let in_folder = staged
        .files
        .iter()
        .find(|file| file.file == "Flycast/Dreamcast Racing.opt")
        .expect("the folder file is staged");
    assert_eq!(
        in_folder
            .open
            .codec
            .get(&NativeKey::new(
                "Flycast/Dreamcast Racing.opt",
                None,
                "reicast_internal_resolution"
            ))
            .expect("reads"),
        Some(Value::String("1920x1440".to_owned())),
        "the core's option follows into the folder"
    );
    assert_eq!(staged.entries.len(), 2, "the copy is not judged");
}

#[test]
fn a_run_apply_refuses_as_a_whole_is_refused_for_the_probe_too() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = support::retroarch::native(&home);
    let install = &adapter.installs()[0];
    let global = |file: &str, key: &str, value: &str| NativeEntry {
        target: "retroarch".to_owned(),
        scope: Scope::Global,
        key: NativeKey::new(file, None, key),
        setting: Setting::Set(Value::String(value.to_owned())),
        at: Place {
            file: "emulators/retroarch.toml".into(),
            line: 1,
        },
    };
    let moved = global("retroarch.cfg", "rgui_config_directory", "/elsewhere");
    let option = global("Flycast.opt", "reicast_texupscale", "4");

    let refused = stage_for_probe(&adapter, install, &[&moved, &option])
        .err()
        .expect("the folders move and a file is written in them");

    assert!(refused.contains("rgui_config_directory"), "{refused}");
    assert!(stage_for_probe(&adapter, install, &[&moved]).is_ok());
}
