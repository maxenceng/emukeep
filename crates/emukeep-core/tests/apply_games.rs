//! Per-game settings and content: staged in the game's own files, judged as one run, and written
//! only when the whole target is.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run};

const GAME_FILE: &str = ".local/share/dolphin-emu/GameSettings/GM4E01.ini";

#[test]
fn a_games_entry_creates_the_games_file_holding_only_what_the_intent_sets() {
    let fixture = machine(
        "dolphin-native",
        "dolphin",
        "[game.GM4E01.\"GameSettings.ini\".Video_Settings]\nInternalResolution = 4\n",
    );
    let path = fixture.home.path().join(GAME_FILE);
    assert!(!path.exists());

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(&path).expect("created"),
        "[Video_Settings]\nInternalResolution = 4\n"
    );
}

const DUCK_GAME: &str = ".local/share/duckstation/gamesettings/SLUS-00594.ini";
const CHT: &str = "[Mine]\n80010000 0001\n";

#[test]
fn a_games_file_that_exists_keeps_everything_but_the_keys_the_intent_names() {
    let fixture = machine(
        "duckstation-native",
        "duckstation",
        "[game.SLUS-00594.\"GameSettings.ini\".GPU]\nResolutionScale = 6\n",
    );
    let before = fixture.home.read(DUCK_GAME);
    assert!(before.contains("ResolutionScale = 4"), "{before}");

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(DUCK_GAME),
        before.replace("ResolutionScale = 4", "ResolutionScale = 6")
    );
}

#[test]
fn a_file_is_placed_before_a_name_in_it_is_enabled_whatever_order_the_intent_lists_them() {
    let fixture = machine(
        "duckstation-native",
        "duckstation",
        "[game.SLUS-00594]\nenable = [\"Mine\"]\nplace = [\"a/patch.cht\"]\n",
    );
    fixture.intent_file("files/a/patch.cht", CHT);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let patches = fixture
        .home
        .path()
        .join(".local/share/duckstation/patches/SLUS-00594.cht");
    assert_eq!(fs::read_to_string(patches).expect("placed"), CHT);
    assert!(fixture.home.read(DUCK_GAME).contains("Enable = Mine"));
}

#[test]
fn an_adapter_refusal_refuses_the_target_and_nothing_of_any_game_is_written() {
    // The second game places two different files at one destination, which holds one.
    let fixture = machine(
        "duckstation-native",
        "duckstation",
        "[game.SLUS-00594.\"GameSettings.ini\".GPU]\nResolutionScale = 6\n\
         [game.SCES-02153]\nplace = [\"a/one.cht\", \"a/two.cht\"]\n",
    );
    fixture.intent_file("files/a/one.cht", CHT);
    fixture.intent_file("files/a/two.cht", "[Other]\n80010000 0002\n");
    let before = support::doctor::snapshot(fixture.home.path());

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("another content file is already placed"),
        "{reason}"
    );
    assert_eq!(support::doctor::snapshot(fixture.home.path()), before);
}

#[test]
fn a_run_the_adapter_judges_wrong_as_a_whole_is_refused_before_anything_is_saved() {
    // A later disc of a set has no settings file DuckStation reads, unless the first disc asks.
    let fixture = machine(
        "duckstation-native",
        "duckstation",
        "[game.SLUS-00594.\"GameSettings.ini\".GPU]\nResolutionScale = 6\n\
         [game.SCUS-94164.\"GameSettings.ini\".GPU]\nResolutionScale = 2\n",
    );
    let before = support::doctor::snapshot(fixture.home.path());

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("later disc of a set"), "{reason}");
    assert_eq!(support::doctor::snapshot(fixture.home.path()), before);
}

#[test]
fn a_game_with_entries_in_two_files_is_refused_for_it_has_one_settings_file() {
    let fixture = machine(
        "dolphin-native",
        "dolphin",
        "[game.GM4E01.\"GameSettings.ini\".Video_Settings]\nInternalResolution = 4\n\
         [game.GM4E01.\"Other.ini\".Section]\nKey = 1\n",
    );

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(
        report.targets[0].reason.as_deref(),
        Some(
            "game `GM4E01` has entries in GameSettings.ini and Other.ini: a game has one settings file"
        )
    );
    assert!(!fixture.home.path().join(GAME_FILE).exists());
}
