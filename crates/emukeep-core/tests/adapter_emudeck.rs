//! The EmuDeck adapter on fixture homes: what it detects, its AutoMap state by EmuDeck's own
//! launcher rules, and the copies it asks to be written with a mirrored key.

mod support;

use std::fs;

use emukeep_core::adapters::{
    Adapter, AdapterError, AutoMap, AutoMapEmulator, EmuDeckAdapter, Host,
};
use emukeep_core::intent::{NativeEntry, NativeKey, Setting, Value};
use support::homes::{Home, set, unset};

const CONFIG: &str = ".config/EmuDeck";

fn adapter(home: &Home) -> EmuDeckAdapter {
    EmuDeckAdapter::new("emudeck", Host::at(home.path()))
}

fn deck(home: &Home, product: &str) -> EmuDeckAdapter {
    let host = Host {
        product_name: Some(product.to_owned()),
        board_vendor: Some("Valve".to_owned()),
        ..Host::at(home.path())
    };
    EmuDeckAdapter::new("emudeck", host)
}

fn write(home: &Home, file: &str, text: &str) {
    fs::write(home.path().join(CONFIG).join(file), text).expect("write a settings file");
}

fn json_key(key: &str) -> NativeKey {
    NativeKey::new("settings.json", Some("automap"), key)
}

fn sh_key(key: &str) -> NativeKey {
    NativeKey::new("settings.sh", None, key)
}

#[test]
fn emudeck_is_found_by_its_settings_json_and_has_both_files() {
    let home = Home::from_fixture("emudeck");

    let installs = adapter(&home).installs();

    assert_eq!(installs.len(), 1);
    let files: Vec<_> = installs[0].files.keys().map(String::as_str).collect();
    assert_eq!(files, ["settings.json", "settings.sh"]);
    assert_eq!(
        installs[0].files["settings.json"],
        home.path().join(CONFIG).join("settings.json")
    );
    assert_eq!(
        adapter(&home)
            .version_scheme()
            .map(|s| installs[0].version.as_ref().map(|v| s.format(v))),
        Some(Some("2.7.1".to_owned())),
        "the app's own version"
    );
}

#[test]
fn without_settings_json_there_is_no_install_whatever_else_is_there() {
    let home = Home::from_fixture("emudeck");
    fs::remove_file(home.path().join(CONFIG).join("settings.json")).expect("remove the json");

    assert!(adapter(&home).installs().is_empty());
    assert_eq!(adapter(&home).automap().expect("no error"), None);
}

#[test]
fn a_file_that_is_not_one_of_the_two_is_unknown() {
    let home = Home::from_fixture("emudeck");
    let adapter = adapter(&home);

    let err = adapter
        .open(&adapter.installs()[0], "settings.xml")
        .err()
        .expect("refused");

    assert!(matches!(err, AdapterError::UnknownFile { .. }), "{err:?}");
}

fn state(adapter: &EmuDeckAdapter, emulator: AutoMapEmulator) -> AutoMap {
    adapter
        .automap()
        .expect("readable")
        .expect("installed")
        .into_iter()
        .find(|state| state.emulator == emulator)
        .expect("a state for the emulator")
}

#[test]
fn automap_is_read_for_dolphin_cemu_and_ryubing_and_the_fixture_has_it_off() {
    let home = Home::from_fixture("emudeck");

    let states = adapter(&home)
        .automap()
        .expect("readable")
        .expect("installed");

    let names: Vec<_> = states.iter().map(|s| s.emulator.name()).collect();
    assert_eq!(names, ["dolphin", "cemu", "ryubing"]);
    for state in &states {
        assert!(
            !state.on && !state.on_after_emudeck_applies && state.agrees(),
            "{state:?}"
        );
        assert_eq!(state.launcher_value.as_deref(), Some("false"));
        assert_eq!(state.app_value, "false");
    }
}

#[test]
fn ryubing_is_the_switch_variable_and_the_yuzu_key() {
    let home = Home::from_fixture("emudeck");
    write(
        &home,
        "settings.sh",
        "autoMapSwitch=true\nautoMapDolphin=false\n",
    );

    let adapter = adapter(&home);

    assert!(state(&adapter, AutoMapEmulator::Ryubing).on);
    assert!(!state(&adapter, AutoMapEmulator::Dolphin).on);
    assert!(
        !state(&adapter, AutoMapEmulator::Ryubing).agrees(),
        "the json says false"
    );
}

#[test]
fn an_empty_variable_is_off_on_a_deck_and_on_anywhere_else() {
    for (product, on) in [
        ("Jupiter", false),
        ("Galileo", false),
        ("B550M Phantom Gaming 4", true),
    ] {
        let home = Home::from_fixture("emudeck");
        write(&home, "settings.sh", "autoMapDolphin=\nautoMapCemu=''\n");

        let adapter = deck(&home, product);

        assert_eq!(
            state(&adapter, AutoMapEmulator::Dolphin).on,
            on,
            "{product}"
        );
        assert_eq!(
            state(&adapter, AutoMapEmulator::Cemu).on,
            on,
            "{product}, quoted"
        );
    }
}

#[test]
fn an_unset_variable_is_off_on_a_deck_too_as_the_launchers_test_for_empty() {
    let home = Home::from_fixture("emudeck");
    write(&home, "settings.sh", "#!/usr/bin/env bash\n");

    let on_deck = state(&deck(&home, "Jupiter"), AutoMapEmulator::Cemu);
    let elsewhere = state(&adapter(&home), AutoMapEmulator::Cemu);

    assert_eq!(on_deck.launcher_value, None);
    assert!(!on_deck.on);
    assert!(elsewhere.on);
}

#[test]
fn a_missing_settings_sh_sets_nothing() {
    let home = Home::from_fixture("emudeck");
    fs::remove_file(home.path().join(CONFIG).join("settings.sh")).expect("remove the script");

    let elsewhere = state(&adapter(&home), AutoMapEmulator::Dolphin);

    assert_eq!(elsewhere.launcher_value, None);
    assert!(elsewhere.on);
}

#[test]
fn null_and_true_are_on_and_a_quoted_false_is_off() {
    let home = Home::from_fixture("emudeck");
    write(
        &home,
        "settings.sh",
        "autoMapDolphin=null\nautoMapCemu=true\nautoMapSwitch=\"false\"\n",
    );
    let adapter = adapter(&home);

    assert!(state(&adapter, AutoMapEmulator::Dolphin).on);
    assert!(state(&adapter, AutoMapEmulator::Cemu).on);
    assert!(!state(&adapter, AutoMapEmulator::Ryubing).on);
}

#[test]
fn settings_json_with_the_toggle_null_or_absent_would_write_null_and_so_turn_it_on() {
    let home = Home::from_fixture("emudeck");
    write(
        &home,
        "settings.json",
        "{\"version\": \"2.7.1\", \"automap\": {\"dolphin\": null}}\n",
    );

    let adapter = adapter(&home);
    let dolphin = state(&adapter, AutoMapEmulator::Dolphin);
    let cemu = state(&adapter, AutoMapEmulator::Cemu);

    assert_eq!(dolphin.app_value, "null");
    assert_eq!(cemu.app_value, "null");
    assert!(!dolphin.on && dolphin.on_after_emudeck_applies && !dolphin.agrees());
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_and_never_a_state() {
    let home = Home::from_fixture("emudeck");
    let sh = home.path().join(CONFIG).join("settings.sh");
    fs::remove_file(&sh).expect("remove the script");
    fs::create_dir(&sh).expect("a directory where the script is");

    let err = adapter(&home).automap().expect_err("unreadable");

    assert!(matches!(err, AdapterError::Io { .. }), "{err:?}");
}

#[test]
fn a_settings_file_the_codec_refuses_is_an_error_naming_it() {
    let home = Home::from_fixture("emudeck");
    write(
        &home,
        "settings.sh",
        "autoMapDolphin=false\nrm -rf nothing\n",
    );

    let err = adapter(&home).automap().expect_err("refused");

    assert!(err.to_string().contains("settings.sh:2"), "{err}");
}

fn entries(adapter: &EmuDeckAdapter, entries: &[NativeEntry]) -> emukeep_core::adapters::Mirrored {
    adapter.mirror(entries).expect("mirrored")
}

#[test]
fn a_mirrored_key_is_asked_to_be_written_with_its_twin() {
    let home = Home::from_fixture("emudeck");
    let asked = [set("emudeck", &json_key("yuzu"), Value::Boolean(true))];

    let mirrored = entries(&adapter(&home), &asked);

    assert_eq!(mirrored.entries.len(), 1);
    assert_eq!(mirrored.entries[0].key, sh_key("autoMapSwitch"));
    assert_eq!(
        mirrored.entries[0].setting,
        Setting::Set(Value::Boolean(true))
    );
    assert_eq!(mirrored.entries[0].scope, asked[0].scope);
    assert!(mirrored.warnings.is_empty());
}

#[test]
fn unsetting_a_mirrored_key_makes_its_twin_null_as_jq_would() {
    let home = Home::from_fixture("emudeck");
    let asked = [unset("emudeck", &json_key("cemu"))];

    let mirrored = entries(&adapter(&home), &asked);

    assert_eq!(
        mirrored.entries[0].setting,
        Setting::Set(Value::String("null".into()))
    );
}

#[test]
fn a_json_key_with_no_known_twin_is_alone_and_warned_about() {
    let home = Home::from_fixture("emudeck");
    let key = NativeKey::new("settings.json", None, "autosave");
    let asked = [set("emudeck", &key, Value::Boolean(true))];

    let mirrored = entries(&adapter(&home), &asked);

    assert!(mirrored.entries.is_empty());
    assert_eq!(
        mirrored.warnings,
        [
            "settings.json › autosave has no copy in settings.sh that emukeep knows of: EmuDeck's launchers will not see it until EmuDeck applies its settings again"
        ]
    );
}

#[test]
fn a_key_of_settings_sh_is_written_as_it_is_with_no_warning() {
    let home = Home::from_fixture("emudeck");
    let asked = [set(
        "emudeck",
        &sh_key("autoMapDolphin"),
        Value::Boolean(true),
    )];

    let mirrored = entries(&adapter(&home), &asked);

    assert_eq!(mirrored, emukeep_core::adapters::Mirrored::default());
}

#[test]
fn a_twin_the_intent_sets_too_is_two_inputs_for_one_destination_and_refused() {
    let home = Home::from_fixture("emudeck");
    let asked = [
        set("emudeck", &json_key("dolphin"), Value::Boolean(true)),
        set("emudeck", &sh_key("autoMapDolphin"), Value::Boolean(false)),
    ];

    let err = adapter(&home).mirror(&asked).expect_err("refused");

    assert!(
        matches!(err, AdapterError::MirrorConflict { .. }),
        "{err:?}"
    );
    assert!(
        err.to_string().contains("settings.sh › autoMapDolphin"),
        "{err}"
    );
}

#[test]
fn the_app_running_is_told_by_its_process() {
    use emukeep_core::adapters::RunState;
    use support::contract::FakeProcesses;
    let home = Home::from_fixture("emudeck");
    let adapter = adapter(&home);

    for name in ["emudeck", "EmuDeck", "EmuDeck.AppImage"] {
        let running = FakeProcesses {
            names: vec!["bash", name],
            flatpak: vec![],
        };
        assert_eq!(adapter.is_running(&running), RunState::Running, "{name}");
    }
    let idle = FakeProcesses {
        names: vec!["bash", "es-de", "emudeck-helper"],
        flatpak: vec![],
    };
    assert_eq!(adapter.is_running(&idle), RunState::NotRunning);
}
