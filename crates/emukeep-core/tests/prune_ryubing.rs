//! `prune` on Ryubing: a game's `Config.json` replaces the global one, so it is never pruned key by
//! key, and goes only when it holds exactly what the global config holds.

mod support;

use emukeep_core::apply::prune::{Report, Whole};
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const GLOBAL: &str = ".config/Ryujinx/Config.json";
const GAME: &str = ".config/Ryujinx/games/01007300020fa000/Config.json";
const OTHER: &str = ".config/Ryujinx/games/0100000000010000/Config.json";

fn go(fixture: &Fixture, apply: bool) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &["ryubing"], apply, &backups)
}

#[test]
fn a_game_file_that_differs_in_one_value_is_left_whole_and_never_pruned_by_key() {
    let fixture = machine("ryubing-native", "ryubing", "");
    let before = fixture.home.read(GAME);

    let report = go(&fixture, true);

    for file in &report.targets[0].files {
        assert!(file.redundant.is_empty(), "{file:?}");
        assert!(!file.deleted, "{file:?}");
        assert!(matches!(file.whole, Some(Whole::Kept(_))), "{file:?}");
    }
    assert_eq!(fixture.home.read(GAME), before);
}

#[test]
fn a_game_file_holding_what_the_global_config_holds_is_deleted_whatever_its_layout() {
    let fixture = machine("ryubing-native", "ryubing", "");
    let global = fixture.home.read(GLOBAL);
    // The same settings, laid out on other lines.
    let compact: String = global.lines().map(str::trim).collect::<Vec<_>>().join("");
    write(&fixture, GAME, &compact);
    assert!(go(&fixture, false).targets[0].files.iter().any(|f| {
        f.deleted
            || f.whole
                .as_ref()
                .is_some_and(|w| matches!(w, Whole::Same { .. }))
    }));

    go(&fixture, true);

    assert!(!fixture.home.path().join(GAME).exists());
    assert!(fixture.home.path().join(OTHER).exists());
}

#[test]
fn a_game_file_the_intent_sets_a_key_in_is_kept() {
    let fixture = machine(
        "ryubing-native",
        "ryubing",
        "[game.01007300020fa000.\"Config.json\"]\nres_scale = 1\n",
    );
    let global = fixture.home.read(GLOBAL);
    write(&fixture, GAME, &global);

    go(&fixture, true);

    assert!(fixture.home.path().join(GAME).exists());
}

#[test]
fn a_game_file_a_layout_for_the_game_writes_is_kept_even_when_equal_to_the_global_config() {
    let fixture = machine("ryubing-native", "ryubing", "");
    fixture.intent_file(
        "emukeep.toml",
        "[layout.switch]\n[layout.switch.game.01007300020fa000]\na = \"south\"\n",
    );
    let global = fixture.home.read(GLOBAL);
    write(&fixture, GAME, &global);
    write(&fixture, OTHER, &global);

    go(&fixture, true);

    // The layout writes its bindings into this game's file, so it is the game's own.
    assert!(fixture.home.path().join(GAME).exists());
    assert!(!fixture.home.path().join(OTHER).exists());
}

#[test]
fn a_whole_number_written_with_a_point_is_the_same_value() {
    let fixture = machine("ryubing-native", "ryubing", "");
    let global = fixture.home.read(GLOBAL);
    assert!(global.contains("\"audio_volume\": 1,"));
    write(
        &fixture,
        GAME,
        &global.replace("\"audio_volume\": 1,", "\"audio_volume\": 1.0,"),
    );

    go(&fixture, true);

    assert!(!fixture.home.path().join(GAME).exists());
}
