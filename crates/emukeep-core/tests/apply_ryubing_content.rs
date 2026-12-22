//! `apply` of Ryubing's content: mods placed whole and turned on in `mods.json`, and cheat files
//! placed with the intent deciding which cheats are on.

mod support;

use std::fs;
use std::os::unix::fs::symlink;

use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, run, run_admitted};
use support::doctor::{Fixture, snapshot};
use support::ryubing::{CONFIG, GAME, OTHER_GAME};

fn ryubing(toml: &str) -> Fixture {
    machine("ryubing-native", "ryubing", toml)
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

fn contents(fixture: &Fixture, game: &str) -> std::path::PathBuf {
    fixture
        .home
        .path()
        .join(CONFIG)
        .join("mods/contents")
        .join(game)
}

fn mods_json(fixture: &Fixture, game: &str) -> std::path::PathBuf {
    fixture
        .home
        .path()
        .join(CONFIG)
        .join("games")
        .join(game)
        .join("mods.json")
}

/// Writes the `mods.json` Ryubing keeps for a game: each mod named, with the folder it is in and
/// whether it is on.
fn write_mods_json(fixture: &Fixture, game: &str, mods: &[(&str, bool)]) {
    let items: Vec<String> = mods
        .iter()
        .map(|(name, enabled)| {
            format!(
                "    {{\n      \"name\": \"{name}\",\n      \"path\": \"{}\",\n      \"enabled\": {enabled}\n    }}",
                contents(fixture, game).join(name).display()
            )
        })
        .collect();
    fs::write(
        mods_json(fixture, game),
        format!("{{\n  \"mods\": [\n{}\n  ]\n}}\n", items.join(",\n")),
    )
    .expect("write mods.json");
}

/// Whether the one target was refused, with a report that says `text`.
fn refused_with(report: &emukeep_core::apply::Report, text: &str) -> bool {
    report.targets[0].status == Status::Refused && format!("{report:?}").contains(text)
}

fn with_files(toml: &str) -> Fixture {
    let fixture = ryubing(toml);
    fixture.intent_file("files/mods/Fresh/exefs/main.pchtxt", "patch");
    fixture.intent_file("files/mods/Fresh/README.txt", "hello");
    fixture.intent_file(
        "files/mods/Widescreen/exefs/main.pchtxt",
        "a different patch",
    );
    fixture.intent_file(
        "files/cheats/89abcdef01234567.txt",
        "[Fly]\n04000000 1 2\n[Run Fast]\n04000000 3 4\n",
    );
    fixture.intent_file("files/cheats/notes.txt", "[Fly]\n1\n");
    fixture
}

#[test]
fn a_mod_is_placed_whole_and_a_second_run_changes_nothing() {
    let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"mods/Fresh\"]\n"));

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let placed = contents(&fixture, GAME).join("Fresh");
    assert_eq!(
        fs::read_to_string(placed.join("exefs/main.pchtxt")).expect("read"),
        "patch"
    );
    assert_eq!(
        fs::read_to_string(placed.join("README.txt")).expect("read"),
        "hello"
    );
    let once = snapshot(fixture.home.path());

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), once);
}

#[test]
fn a_different_mod_of_the_name_is_replaced_whole_and_the_other_mods_are_untouched() {
    let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"mods/Widescreen\"]\n"));
    let folder = contents(&fixture, GAME);
    fs::write(folder.join("Widescreen/stale.txt"), "left over").expect("write");
    let textures = fs::read(folder.join("Textures/exefs/main.pchtxt")).expect("read");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(folder.join("Widescreen/exefs/main.pchtxt")).expect("read"),
        "a different patch"
    );
    assert!(
        !folder.join("Widescreen/stale.txt").exists(),
        "replaced, not merged"
    );
    assert_eq!(
        fs::read(folder.join("Textures/exefs/main.pchtxt")).expect("read"),
        textures
    );
}

#[test]
fn a_title_folder_that_exists_in_another_case_is_used() {
    let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"mods/Fresh\"]\n"));
    let base = fixture.home.path().join(CONFIG).join("mods/contents");
    fs::rename(base.join(GAME), base.join(GAME.to_uppercase())).expect("rename");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        base.join(GAME.to_uppercase())
            .join("Fresh/README.txt")
            .exists()
    );
    assert!(!base.join(GAME).exists(), "no second folder");
}

#[test]
fn a_symlink_at_the_destination_is_replaced_and_what_it_pointed_at_is_never_written() {
    let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"mods/Widescreen\"]\n"));
    let folder = contents(&fixture, GAME);
    let elsewhere = fixture.home.path().join("elsewhere");
    fs::rename(folder.join("Widescreen"), &elsewhere).expect("move");
    symlink(&elsewhere, folder.join("Widescreen")).expect("link");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        !fs::symlink_metadata(folder.join("Widescreen"))
            .expect("meta")
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(elsewhere.join("exefs/main.pchtxt")).expect("read"),
        "# Widescreen: placeholder patch text\n"
    );
}

#[test]
fn a_mod_that_mods_json_turns_off_is_turned_on_and_one_placed_the_same_run_too() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"mods/Fresh\"]\nenable = [\"Fresh\", \"Widescreen\"]\n"
    ));
    write_mods_json(
        &fixture,
        GAME,
        &[("Fresh", false), ("Widescreen", false), ("Textures", false)],
    );
    let before = fs::read_to_string(mods_json(&fixture, GAME)).expect("read");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let after = fs::read_to_string(mods_json(&fixture, GAME)).expect("read");
    assert_eq!(after.matches("\"enabled\": true").count(), 2, "{after}");
    assert_eq!(
        after.matches("\"enabled\": false").count(),
        1,
        "Textures is not named: {after}"
    );
    assert_eq!(
        after.len() + 2,
        before.len(),
        "only the two flags changed: {after}"
    );
    assert!(
        report.targets[0].changes.iter().any(
            |c| matches!(c, Change::Enabled { game, name } if game == GAME && name == "Fresh")
        ),
        "{:?}",
        report.targets[0].changes
    );
    let once = snapshot(fixture.home.path());
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
    assert_eq!(snapshot(fixture.home.path()), once);
}

#[test]
fn enabling_a_mod_that_is_on_or_when_mods_json_does_not_exist_writes_nothing() {
    let fixture = with_files(&format!("[game.{GAME}]\nenable = [\"Widescreen\"]\n"));
    assert!(!mods_json(&fixture, GAME).exists());
    let before = snapshot(fixture.home.path());

    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
    assert_eq!(snapshot(fixture.home.path()), before);

    write_mods_json(&fixture, GAME, &[("Widescreen", true)]);
    let before = snapshot(fixture.home.path());
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_mod_the_game_does_not_have_is_refused_naming_the_mod_and_the_game_and_nothing_is_written() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"mods/Fresh\"]\nenable = [\"Nowhere\"]\n"
    ));
    let before = snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().unwrap_or_default();
    assert!(
        reason.contains("Nowhere") && reason.contains(GAME),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_mod_of_another_game_is_not_this_games() {
    let fixture = with_files(&format!("[game.{OTHER_GAME}]\nenable = [\"Textures\"]\n"));

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
}

#[test]
fn a_cheat_file_is_placed_by_its_build_id_and_the_intent_decides_which_cheats_are_on() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"cheats/89abcdef01234567.txt\"]\nenable = [\"Run Fast\"]\n"
    ));
    let folder = contents(&fixture, GAME).join("cheats");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(folder.join("89abcdef01234567.txt")).expect("read"),
        "[Fly]\n04000000 1 2\n[Run Fast]\n04000000 3 4\n"
    );
    assert_eq!(
        fs::read_to_string(folder.join("enabled.txt")).expect("read"),
        "89ABCDEF01234567-<Run Fast Cheat>\n",
        "exactly the enabled cheats, and the cheat the file had on is off"
    );
    let once = snapshot(fixture.home.path());
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
    assert_eq!(snapshot(fixture.home.path()), once);
}

#[test]
fn an_existing_cheat_file_is_enabled_by_name_in_every_file_that_has_it() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nenable = [\"Infinite HP\", \"Moon Jump\"]\n"
    ));
    let folder = contents(&fixture, GAME).join("cheats");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(folder.join("enabled.txt")).expect("read"),
        "0123456789ABCDEF-<Infinite HP Cheat>\n0123456789ABCDEF-<Moon Jump Cheat>\n"
    );
}

#[test]
fn a_game_with_no_cheat_in_the_intent_keeps_its_enabled_list() {
    let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"mods/Fresh\"]\n"));
    let path = contents(&fixture, GAME).join("cheats/enabled.txt");
    let before = fs::read_to_string(&path).expect("read");

    apply(&fixture);

    assert_eq!(fs::read_to_string(&path).expect("read"), before);
}

#[test]
fn a_txt_file_that_is_no_build_id_is_refused_by_name_and_so_is_an_unknown_cheat() {
    let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"cheats/notes.txt\"]\n"));
    let before = snapshot(fixture.home.path());
    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().unwrap_or_default();
    assert!(
        reason.contains("notes.txt") && reason.contains("build id"),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);

    let fixture = with_files(&format!("[game.{GAME}]\nenable = [\"No Such Cheat\"]\n"));
    let before = snapshot(fixture.home.path());
    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn two_different_files_for_one_cheat_destination_are_refused_naming_both() {
    // Same destination name from two folders with different text.
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"cheats/89abcdef01234567.txt\", \"more/89abcdef01234567.txt\"]\n"
    ));
    fixture.intent_file("files/more/89abcdef01234567.txt", "[Other]\n1\n");
    let before = snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().unwrap_or_default();
    assert!(
        reason.contains("cheats/89abcdef01234567.txt")
            && reason.contains("more/89abcdef01234567.txt"),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn content_without_a_game_is_refused_naming_the_entry() {
    let fixture = with_files("place = [\"mods/Fresh\"]\n");

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("mods/Fresh"),
        "{outcome:?}"
    );
}

#[test]
fn a_mod_folder_named_cheats_is_refused_as_it_would_replace_the_games_cheats() {
    for name in ["cheats", "Cheats"] {
        let fixture = with_files(&format!("[game.{GAME}]\nplace = [\"mods/{name}\"]\n"));
        fixture.intent_file(
            &format!("files/mods/{name}/89abcdef01234567.txt"),
            "[A]\n1\n",
        );
        let kept = contents(&fixture, GAME).join("cheats/0123456789abcdef.txt");
        fs::create_dir_all(kept.parent().expect("parent")).expect("cheats");
        fs::write(&kept, "[Mine]\n1\n").expect("write");
        let before = snapshot(fixture.home.path());

        let report = apply(&fixture);

        assert!(refused_with(&report, name), "{report:?}");
        assert_eq!(snapshot(fixture.home.path()), before);
    }
}

#[test]
fn enabling_the_cheats_folder_as_a_mod_is_refused() {
    let fixture = with_files(&format!("[game.{GAME}]\nenable = [\"cheats\"]\n"));
    fs::create_dir_all(contents(&fixture, GAME).join("cheats")).expect("cheats");

    let report = apply(&fixture);

    assert!(refused_with(&report, ""), "{report:?}");
}

#[test]
fn a_cheat_file_replaces_the_one_for_its_build_id_whatever_its_case() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"cheats/89abcdef01234567.txt\"]\nenable = [\"Fly\"]\n"
    ));
    let cheats = contents(&fixture, GAME).join("cheats");
    fs::create_dir_all(&cheats).expect("cheats");
    let held = cheats.join("89ABCDEF01234567.txt");
    fs::write(&held, "[Old]\n1\n").expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(fs::read_to_string(&held).expect("read").contains("[Fly]"));
    assert!(!cheats.join("89abcdef01234567.txt").exists());
}

#[test]
fn two_different_cheat_files_for_one_build_id_in_two_cases_are_refused() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"cheats/89abcdef01234567.txt\", \"more/89ABCDEF01234567.txt\"]\n"
    ));
    fixture.intent_file("files/more/89ABCDEF01234567.txt", "[Other]\n1\n");
    let before = snapshot(fixture.home.path());

    let report = apply(&fixture);

    assert!(refused_with(&report, ""), "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_cheats_folder_that_cannot_be_read_is_reported_and_not_taken_as_empty() {
    let fixture = with_files(&format!("[game.{GAME}]\nenable = [\"Fly\"]\n"));
    let dir = contents(&fixture, GAME);
    fs::create_dir_all(dir.join("cheats")).expect("contents");
    fs::remove_dir_all(dir.join("cheats")).expect("remove");
    // A file where the folder belongs cannot be listed, whoever runs the test.
    fs::write(dir.join("cheats"), "not a folder").expect("write");

    let report = apply(&fixture);

    assert!(
        refused_with(&report, &dir.join("cheats").display().to_string()),
        "{report:?}"
    );
}

#[test]
fn content_alone_leaves_the_games_settings_as_they_are() {
    const NEW: &str = "01007300020fb000";
    let global = "[\"Config.json\"]\ndocked_mode = false\n";
    // A game with no file keeps reading the global one.
    let fixture = with_files(&format!("{global}[game.{NEW}]\nplace = [\"mods/Fresh\"]\n"));
    let report = apply(&fixture);
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(contents(&fixture, NEW).join("Fresh").is_dir());
    let games = fixture.home.path().join(CONFIG).join("games");
    assert!(!games.join(NEW).exists());

    // A game with its own file keeps its values, and the one that differs is named.
    let fixture = with_files(&format!(
        "{global}[game.{GAME}]\nplace = [\"mods/Fresh\"]\n"
    ));
    let file = mods_json(&fixture, GAME).with_file_name("Config.json");
    let before = fs::read(&file).expect("read");
    let report = apply(&fixture);
    assert_eq!(fs::read(&file).expect("read"), before);
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains(&format!("{GAME}/Config.json")) && w.contains("docked_mode")),
        "{report:?}"
    );
}

#[test]
fn a_name_that_is_both_a_mod_and_a_cheat_is_refused() {
    let fixture = with_files(&format!(
        "[game.{GAME}]\nplace = [\"mods/Fly\", \"cheats/89abcdef01234567.txt\"]\nenable = [\"Fly\"]\n"
    ));
    fixture.intent_file("files/mods/Fly/exefs/main.pchtxt", "patch");
    let before = snapshot(fixture.home.path());

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert!(
        refused_with(&report, "both a mod and a cheat"),
        "{report:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_mods_json_whose_mods_are_no_list_is_refused() {
    let fixture = with_files(&format!("[game.{GAME}]\nenable = [\"Widescreen\"]\n"));
    fs::write(mods_json(&fixture, GAME), "{\"mods\": {}}").expect("write");

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert!(refused_with(&report, "not a list of mods"), "{report:?}");
}
