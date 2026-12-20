//! `apply` of a game's cheats and shader preset on RetroArch's native fixture home: where each is
//! placed, what is refused, and what is said when RetroArch would not load what was placed.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run};
use support::doctor::{Fixture, snapshot};
use support::retroarch::{CONFIG, set_in_config};

const CHEAT: &str = "cheats = 1\n\ncheat0_desc = \"Fly\"\ncheat0_code = \"11111111 22222222\"\ncheat0_enable = false\n";
const PRESET: &str = "shaders = 1\nshader0 = \"crt.slang\"\n";
const PLACE_BOTH: &str =
    "[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\", \"Flycast/crt.slangp\"]\n";

fn with_files(toml: &str) -> Fixture {
    let fixture = machine("retroarch-native", "retroarch", toml);
    fixture.intent_file("files/Flycast/fly.cht", CHEAT);
    fixture.intent_file("files/Flycast/crt.slangp", PRESET);
    fixture.intent_file("files/other/Flycast/fly.cht", "cheats = 0\n");
    fixture.intent_file("files/Flycast/notes.txt", "text");
    fixture.intent_file("files/Flycast/old.glslp", "text");
    fixture.intent_file("files/Flycats/typo.cht", CHEAT);
    fixture.intent_file("files/loose.cht", CHEAT);
    fixture
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

fn read(fixture: &Fixture, relative: &str) -> String {
    fixture.home.read(&format!("{CONFIG}/{relative}"))
}

#[test]
fn a_cheat_and_a_preset_are_placed_under_the_core_by_the_games_name() {
    let fixture = with_files(PLACE_BOTH);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(read(&fixture, "cheats/Flycast/Jet Set.cht"), CHEAT);
    assert_eq!(read(&fixture, "config/Flycast/Jet Set.slangp"), PRESET);
}

#[test]
fn the_cheat_folder_and_the_config_folder_are_the_ones_retroarch_cfg_names() {
    let fixture = with_files(PLACE_BOTH);
    let elsewhere = fixture.home.path().join("elsewhere");
    fs::create_dir_all(elsewhere.join("Flycast")).expect("create");
    set_in_config(
        &fixture.home,
        "cheat_database_path",
        &format!("{}/ch", elsewhere.display()),
    );
    set_in_config(
        &fixture.home,
        "rgui_config_directory",
        &format!("{}", elsewhere.display()),
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(elsewhere.join("ch/Flycast/Jet Set.cht")).expect("placed"),
        CHEAT
    );
    assert_eq!(
        fs::read_to_string(elsewhere.join("Flycast/Jet Set.slangp")).expect("placed"),
        PRESET
    );
}

#[test]
fn a_file_already_there_is_left_alone_a_different_one_is_replaced_and_a_link_is_not_followed() {
    let fixture = with_files(PLACE_BOTH);
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
    let placed = fixture
        .home
        .path()
        .join(CONFIG)
        .join("cheats/Flycast/Jet Set.cht");
    let before = snapshot(fixture.home.path());

    let again = apply(&fixture);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
    assert_eq!(snapshot(fixture.home.path()), before);

    fs::write(&placed, "old").expect("write");
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
    assert_eq!(fs::read_to_string(&placed).expect("read"), CHEAT);

    let target = fixture.home.path().join("elsewhere.cht");
    fs::write(&target, "mine").expect("write");
    fs::remove_file(&placed).expect("remove");
    std::os::unix::fs::symlink(&target, &placed).expect("link");
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
    assert_eq!(fs::read_to_string(&placed).expect("read"), CHEAT);
    assert!(!fs::symlink_metadata(&placed).expect("meta").is_symlink());
    assert_eq!(
        fs::read_to_string(&target).expect("read"),
        "mine",
        "never written through"
    );
}

#[test]
fn two_different_files_for_one_destination_are_refused_naming_both() {
    let fixture = with_files(
        "[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\", \"other/Flycast/fly.cht\"]\n",
    );
    let before = snapshot(fixture.home.path());

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("Flycast/fly.cht"), "{reason}");
    assert!(reason.contains("other/Flycast/fly.cht"), "{reason}");
    assert!(reason.contains("Jet Set.cht"), "{reason}");
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn the_same_file_placed_twice_is_one_placement() {
    let fixture =
        with_files("[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\", \"./Flycast/fly.cht\"]\n");
    assert_eq!(apply(&fixture).targets[0].status, Status::Written);
}

#[test]
fn other_kinds_a_loose_file_an_unknown_core_enable_and_content_without_a_game_are_refused() {
    for (toml, said) in [
        (
            "[game.\"Jet Set\"]\nplace = [\"Flycast/notes.txt\"]\n",
            ".cht",
        ),
        (
            "[game.\"Jet Set\"]\nplace = [\"Flycast/old.glslp\"]\n",
            ".slangp",
        ),
        (
            "[game.\"Jet Set\"]\nplace = [\"loose.cht\"]\n",
            "names its core",
        ),
        (
            "[game.\"Jet Set\"]\nplace = [\"Flycats/typo.cht\"]\n",
            "`Flycats`",
        ),
        (
            "[game.\"Jet Set\"]\nenable = [\"Fly\"]\n",
            "nothing to turn on",
        ),
        ("place = [\"Flycast/fly.cht\"]\n", "content without a game"),
        ("enable = [\"Fly\"]\n", "without a game"),
    ] {
        let fixture = with_files(toml);
        let before = snapshot(fixture.home.path());

        let report = apply(&fixture);

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Refused, "{toml}: {report:?}");
        assert!(
            outcome.reason.as_deref().is_some_and(|r| r.contains(said)),
            "{toml}: {outcome:?}"
        );
        assert_eq!(snapshot(fixture.home.path()), before, "{toml}");
    }
}

#[test]
fn a_cheat_warns_unless_apply_cheats_after_load_is_true_for_the_game() {
    let fixture = with_files("[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n");
    let report = apply(&fixture);
    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("[game.\"Jet Set\".\"Flycast.cfg\"] apply_cheats_after_load = true"),
        "names the entry to add: {warnings:?}"
    );

    // The same run turning it on for the game, for the core, or in retroarch.cfg.
    for toml in [
        "[game.\"Jet Set\".\"Flycast.cfg\"]\napply_cheats_after_load = true\n[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n",
        "[\"Flycast.cfg\"]\napply_cheats_after_load = true\n[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n",
        "[\"retroarch.cfg\"]\napply_cheats_after_load = true\n[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n",
    ] {
        let on = with_files(toml);
        let report = apply(&on);
        assert_eq!(
            report.targets[0].status,
            Status::Written,
            "{toml}: {report:?}"
        );
        assert!(
            report.targets[0].warnings.is_empty(),
            "{toml}: {:?}",
            report.targets[0].warnings
        );
    }

    // The game's own value wins over a core that has it on.
    let off = with_files(
        "[\"Flycast.cfg\"]\napply_cheats_after_load = true\n[game.\"Jet Set\".\"Flycast.cfg\"]\napply_cheats_after_load = false\n[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n",
    );
    assert_eq!(apply(&off).targets[0].warnings.len(), 1);
}

#[test]
fn a_preset_warns_when_the_shader_switches_are_off_for_the_game() {
    let fixture = with_files("[game.\"Jet Set\"]\nplace = [\"Flycast/crt.slangp\"]\n");
    let report = apply(&fixture);
    let warnings = &report.targets[0].warnings;
    assert_eq!(
        warnings.len(),
        1,
        "video_shader_enable is off in the fixture: {warnings:?}"
    );
    assert!(
        warnings[0].contains("[game.\"Jet Set\".\"Flycast.cfg\"] video_shader_enable = true"),
        "{warnings:?}"
    );

    let on = with_files(
        "[game.\"Jet Set\".\"Flycast.cfg\"]\nvideo_shader_enable = true\n[game.\"Jet Set\"]\nplace = [\"Flycast/crt.slangp\"]\n",
    );
    assert!(apply(&on).targets[0].warnings.is_empty());

    let auto_off = with_files(
        "[\"retroarch.cfg\"]\nvideo_shader_enable = true\nauto_shaders_enable = false\n[game.\"Jet Set\"]\nplace = [\"Flycast/crt.slangp\"]\n",
    );
    let warnings = apply(&auto_off).targets[0].warnings.clone();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("auto_shaders_enable = true"),
        "{warnings:?}"
    );
}

#[test]
fn a_cheat_for_an_empty_cheat_folder_is_refused() {
    let fixture = with_files("[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n");
    set_in_config(&fixture.home, "cheat_database_path", "");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("no cheats")),
        "{report:?}"
    );
}

#[test]
fn a_placement_that_cannot_be_saved_leaves_the_link_at_its_destination() {
    // The name is one a file can have, and the sibling file a save goes through cannot.
    let game = "g".repeat(241);
    let fixture = with_files(&format!(
        "[game.\"{game}\"]\nplace = [\"Flycast/fly.cht\"]\n"
    ));
    let target = fixture.home.path().join("elsewhere.cht");
    fs::write(&target, "mine").expect("write");
    let folder = fixture.home.path().join(CONFIG).join("cheats/Flycast");
    let placed = folder.join(format!("{game}.cht"));
    std::os::unix::fs::symlink(&target, &placed).expect("link");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(fs::read_link(&placed).expect("still a link"), target);
    assert_eq!(fs::read_to_string(&target).expect("read"), "mine");
}

#[test]
fn an_override_retroarch_does_not_load_does_not_count_as_turning_cheats_on() {
    let fixture = with_files("[game.\"Jet Set\"]\nplace = [\"Flycast/fly.cht\"]\n");
    set_in_config(&fixture.home, "auto_overrides_enable", "false");
    let core = fixture
        .home
        .path()
        .join(CONFIG)
        .join("config/Flycast/Flycast.cfg");
    fs::write(core, "apply_cheats_after_load = \"true\"\n").expect("write");

    let report = apply(&fixture);

    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("[\"retroarch.cfg\"] apply_cheats_after_load = true"),
        "names an entry that would work: {warnings:?}"
    );
}
