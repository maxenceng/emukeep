mod support;

use emukeep_core::apply::{Change, Status, TargetOutcome, json, text};
use support::apply::{Flags, machine, run as run_without_layouts};
use support::doctor::Fixture;
use support::eden::{
    CONFIG, GAME, GAME_LAYOUT, ID, PROFILE, as_eden_saves, eden, has, lines_of, pad, pads_of, write,
};
use support::layouts::{Pads, run};

const OTHER: &str = "0100000000010000";
const NEVER_LAID_OUT: &str = "0100000000020000";
const NO_GAME_LAYOUT: &str = "[layout.switch]\n";

fn game_of(id: &str) -> String {
    format!(".config/eden/custom/{id}.ini")
}

fn with_the_layout(count: usize) -> Fixture {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(count), Flags::default());
    fixture
}

fn removed(player: usize) -> Change {
    Change::LayoutRemoved {
        player,
        system: "switch".to_owned(),
        game: ID.to_owned(),
    }
}

fn removals(outcome: &TargetOutcome) -> Vec<Change> {
    outcome
        .changes
        .iter()
        .filter(|change| matches!(change, Change::LayoutRemoved { .. }))
        .cloned()
        .collect()
}

#[track_caller]
fn undone(fixture: &Fixture) {
    let game = fixture.home.read(GAME);
    assert!(lines_of(&game, "player_").is_empty(), "{game}");
    has(&game, "[Controls]");
}

#[test]
fn a_layout_taken_out_of_the_intent_leaves_no_line_of_its_players_in_the_game() {
    let fixture = with_the_layout(2);
    let profile = fixture.home.read(PROFILE);
    fixture.intent_file("emukeep.toml", NO_GAME_LAYOUT);

    let report = run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(removals(&report.targets[0]), [removed(1), removed(2)]);
    undone(&fixture);
    assert!(fixture.home.read(GAME).contains("resolution_setup=6"));
    assert_eq!(fixture.home.read(PROFILE), profile, "the profile is kept");
    let again = run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_dry_run_says_what_it_would_remove_and_writes_nothing() {
    let fixture = with_the_layout(1);
    fixture.intent_file("emukeep.toml", NO_GAME_LAYOUT);
    let before = fixture.home.read(GAME);
    let dry = Flags {
        dry_run: true,
        force: false,
    };

    let planned = run(&fixture, &pads_of(1), dry);

    assert_eq!(removals(&planned.targets[0]), [removed(1)]);
    assert_eq!(fixture.home.read(GAME), before);
    let line = format!("would remove the layout of player 1 (switch) for game {ID}\n");
    assert!(text(&planned).contains(&line), "{}", text(&planned));

    let done = run(&fixture, &pads_of(1), Flags::default());

    let line = format!("removed the layout of player 1 (switch) for game {ID}\n");
    assert!(text(&done).contains(&line), "{}", text(&done));
    let object =
        format!(r#"{{"kind":"layout_removed","player":1,"system":"switch","game":"{ID}"}}"#);
    assert!(json(&done).contains(&object), "{}", json(&done));
}

#[test]
fn it_is_undone_with_no_pad_with_pads_that_cannot_be_listed_and_with_no_switch_layout_at_all() {
    for intent in [NO_GAME_LAYOUT, "", "[hotkeys]\n"] {
        for pads in [Some(Vec::new()), None] {
            let fixture = with_the_layout(2);
            fixture.intent_file("emukeep.toml", intent);
            let none = Pads { pads, docked: true };

            let report = run(&fixture, &none, Flags::default());

            assert_eq!(removals(&report.targets[0]).len(), 2, "{report:?}");
            undone(&fixture);
        }
    }
}

#[test]
fn a_layout_still_in_the_intent_is_never_undone_whatever_the_pads_are() {
    let mut unmapped = pad(0);
    unmapped.details.mapping = None;
    for pads in [Some(Vec::new()), None, Some(vec![unmapped])] {
        let fixture = with_the_layout(2);
        let before = fixture.home.read(GAME);
        let pads = Pads { pads, docked: true };

        let report = run(&fixture, &pads, Flags::default());

        assert!(removals(&report.targets[0]).is_empty(), "{report:?}");
        assert_eq!(fixture.home.read(GAME), before);
    }
}

#[test]
fn a_player_under_another_name_or_none_keeps_every_byte() {
    let file = "[Controls]\n\
        player_0_profile_name\\default=false\n\
        player_0_profile_name=mine\n\
        player_0_button_a\\default=false\n\
        player_0_button_a=1\n\
        player_1_button_a\\default=false\n\
        player_1_button_a=1\n\
        player_2_profile_name\\default=false\n\
        player_2_profile_name=emukeep-switch-01007300020FA000\n\
        player_3_profile_name\\default=false\n\
        player_3_profile_name=emukeep-switch-0100000000010000-4\n";
    let fixture = eden(NO_GAME_LAYOUT);
    write(&fixture, GAME, file);

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert!(removals(&report.targets[0]).is_empty(), "{report:?}");
    assert!(report.targets[0].warnings.is_empty(), "{report:?}");
    assert_eq!(fixture.home.read(GAME), file);
}

#[test]
fn only_the_player_with_the_name_loses_its_lines_whatever_was_changed_by_hand() {
    let fixture = eden(NO_GAME_LAYOUT);
    write(
        &fixture,
        GAME,
        "[Controls]\n\
         player_1_profile_name\\use_global=false\n\
         player_1_profile_name\\default=false\n\
         player_1_profile_name=emukeep-switch-01007300020FA000-2\n\
         player_1_button_a\\default=false\n\
         player_1_button_a=\"engine:keyboard,code:1,toggle:0\"\n\
         player_1_connected\\use_global=true\n\
         player_10_button_a\\default=false\n\
         player_10_button_a=1\n\
         vibration_enabled\\use_global=true\n",
    );

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(removals(&report.targets[0]), [removed(2)]);
    assert_eq!(
        fixture.home.read(GAME),
        "[Controls]\n\
         player_10_button_a\\default=false\n\
         player_10_button_a=1\n\
         vibration_enabled\\use_global=true\n"
    );
}

#[test]
fn the_lines_eden_added_go_too() {
    let fixture = with_the_layout(2);
    let saved = as_eden_saves(&fixture.home.read(GAME));
    assert!(saved.contains("player_1_button_slleft="), "{saved}");
    write(&fixture, GAME, &saved);
    fixture.intent_file("emukeep.toml", NO_GAME_LAYOUT);

    run(&fixture, &pads_of(2), Flags::default());

    undone(&fixture);
}

#[test]
fn the_keys_the_intent_sets_for_the_game_stay() {
    let fixture = with_the_layout(2);
    fixture.intent_file("emukeep.toml", NO_GAME_LAYOUT);
    fixture.intent_file(
        "emulators/eden.toml",
        "[game.01007300020FA000.\"custom.ini\".Controls]\n\
         player_0_button_a = \"mine\"\n\
         player_1_connected = false\n",
    );

    let report = run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(removals(&report.targets[0]), [removed(1), removed(2)]);
    let game = fixture.home.read(GAME);
    let left: Vec<_> = lines_of(&game, "player_")
        .into_iter()
        .filter(|line| !line.contains('\\'))
        .collect();
    assert_eq!(
        left,
        ["player_0_button_a=\"mine\"", "player_1_connected=false"],
        "{game}"
    );
    let again = run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn every_game_file_of_every_install_is_undone() {
    let fixture = machine("eden-flatpak", "eden", "");
    let binary = fixture.home.path().join("usr/bin/eden");
    std::fs::create_dir_all(binary.parent().expect("a parent")).expect("create the folder");
    emukeep_testkit::write_executable(&binary, "#!/bin/sh\n");
    fixture.intent_file("emukeep.toml", "");
    let named = |id: &str| {
        format!(
            "[Controls]\nplayer_0_profile_name\\default=false\n\
             player_0_profile_name=emukeep-switch-{id}\n"
        )
    };
    let files = [
        format!(".config/eden/custom/{ID}.ini"),
        format!(".config/eden/custom/{OTHER}.ini"),
        format!(".var/app/dev.eden_emu.eden/config/eden/custom/{ID}.ini"),
    ];
    for (file, id) in files.iter().zip([ID, OTHER, ID]) {
        write(&fixture, file, &named(id));
    }

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    for file in &files {
        assert_eq!(fixture.home.read(file), "[Controls]\n", "{file}");
    }
}

#[test]
fn it_is_undone_by_an_apply_that_writes_nothing_else_for_eden() {
    let fixture = with_the_layout(1);
    fixture.intent_file("emukeep.toml", "");
    let config = fixture.home.read(CONFIG);

    let registry = support::apply::registry(&fixture);
    let report = run_without_layouts(&fixture, &registry, &[], Flags::default());

    assert_eq!(removals(&report.targets[0]), [removed(1)]);
    assert_eq!(fixture.home.read(CONFIG), config);
    undone(&fixture);
}

#[test]
fn a_game_file_that_cannot_be_read_or_a_player_that_cannot_is_a_warning() {
    let fixture = with_the_layout(2);
    fixture.intent_file("emukeep.toml", NO_GAME_LAYOUT);
    let game = fixture.home.read(GAME);
    let twice = game.replacen("[Controls]\n", "[Controls]\nplayer_1_type=0\n", 1);
    write(&fixture, GAME, &twice);
    write(
        &fixture,
        &game_of(OTHER),
        &format!("not a line of an ini file\nplayer_0_profile_name=emukeep-switch-{OTHER}\n"),
    );
    write(
        &fixture,
        &game_of(NEVER_LAID_OUT),
        "not a line of an ini file\n",
    );

    let report = run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(removals(&report.targets[0]), [removed(1)]);
    let warnings = &report.targets[0].warnings;
    assert!(
        !warnings
            .iter()
            .any(|warning| warning.contains(NEVER_LAID_OUT)),
        "{warnings:?}"
    );
    for start in [
        format!("the removed layout of player 2 in game {ID} is not undone for eden: "),
        format!("the removed layout of game {OTHER} is not undone for eden: "),
    ] {
        assert!(
            warnings.iter().any(|warning| warning.starts_with(&start)),
            "{warnings:?}"
        );
    }
    let game = fixture.home.read(GAME);
    assert!(lines_of(&game, "player_0_").is_empty(), "{game}");
    assert!(!lines_of(&game, "player_1_").is_empty(), "{game}");
}
