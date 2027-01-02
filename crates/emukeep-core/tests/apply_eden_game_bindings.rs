mod support;

use emukeep_core::apply::Status;
use support::apply::Flags;
use support::doctor::Fixture;
use support::eden::{
    GAME, GAME_LAYOUT, GUID, PROFILE, as_eden_saves, eden, has, lines_of, pad, pads_of, write,
};
use support::layouts::{Pads, run};

fn button(port: usize, number: u8) -> String {
    format!("\"engine:sdl,port:{port},guid:{GUID},button:{number}\"")
}

#[track_caller]
fn holds_the_layout_of(fixture: &Fixture, player: usize) {
    let game = fixture.home.read(GAME);
    let prefix = format!("player_{player}_");
    has(&game, &format!("{prefix}button_a={}", button(player, 0)));
    has(&game, &format!("{prefix}button_a\\default=false"));
    for key in [
        "button_b",
        "button_x",
        "button_y",
        "button_l",
        "button_r",
        "button_zl",
        "button_zr",
        "button_plus",
        "button_minus",
        "button_home",
        "button_dup",
        "button_ddown",
        "button_dleft",
        "button_dright",
        "button_lstick",
        "button_rstick",
        "lstick",
        "rstick",
        "motionleft",
        "motionright",
        "connected",
        "vibration_enabled",
        "type",
    ] {
        has(&game, &format!("{prefix}{key}\\default=false"));
        let value = lines_of(&game, &format!("{prefix}{key}="));
        assert_eq!(value.len(), 1, "{prefix}{key} in\n{game}");
        assert!(!value[0].contains("keyboard"), "{value:?}");
    }
    has(&game, &format!("{prefix}connected=true"));
    assert!(
        !game
            .lines()
            .any(|line| line.starts_with(&prefix) && line.contains("\\use_global")),
        "{game}"
    );
}

#[test]
fn every_binding_of_both_players_is_in_the_games_file_in_the_form_eden_writes() {
    let fixture = eden(GAME_LAYOUT);

    run(&fixture, &pads_of(2), Flags::default());

    holds_the_layout_of(&fixture, 0);
    holds_the_layout_of(&fixture, 1);
    let game = fixture.home.read(GAME);
    has(
        &game,
        "player_1_profile_name=emukeep-switch-01007300020FA000-2",
    );
    assert!(lines_of(&game, "player_8_").is_empty(), "{game}");
    assert!(
        fixture.home.read(PROFILE).contains("button_a="),
        "the profile is still written"
    );
    let again = run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

const OLDER_EMUKEEP: &str = "[Controls]\n\
player_0_profile_name\\use_global=false\n\
player_0_profile_name\\default=false\n\
player_0_profile_name=emukeep-switch-01007300020FA000\n\
player_1_profile_name\\use_global=false\n\
player_1_profile_name\\default=false\n\
player_1_profile_name=emukeep-switch-01007300020FA000-2\n\
player_1_connected\\use_global=false\n\
player_1_connected\\default=false\n\
player_1_connected=true\n\
vibration_enabled\\use_global=true\n\
player_0_connected\\default=true\n\
player_0_connected=true\n\
player_0_button_a\\default=false\n\
player_0_button_a=\"engine:keyboard,code:67,toggle:0\"\n\
player_1_button_a\\default=false\n\
player_1_button_a=\"engine:keyboard,code:67,toggle:0\"\n\
player_1_motionleft\\default=false\n\
player_1_motionleft=\"engine:keyboard,code:55,toggle:0\"\n\n\
[Renderer]\nresolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=6\n";

#[test]
fn a_file_an_older_emukeep_wrote_and_eden_filled_with_keyboard_keys_gets_the_layout() {
    let fixture = eden(GAME_LAYOUT);
    write(&fixture, GAME, OLDER_EMUKEEP);

    run(&fixture, &pads_of(2), Flags::default());

    holds_the_layout_of(&fixture, 0);
    holds_the_layout_of(&fixture, 1);
    let game = fixture.home.read(GAME);
    has(&game, "vibration_enabled\\use_global=true");
    has(&game, "resolution_setup\\use_global=false");
}

#[test]
fn after_eden_has_started_the_game_the_bindings_are_still_the_layouts() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(2), Flags::default());
    let saved = as_eden_saves(&fixture.home.read(GAME));
    write(&fixture, GAME, &saved);

    run(&fixture, &pads_of(2), Flags::default());

    holds_the_layout_of(&fixture, 0);
    holds_the_layout_of(&fixture, 1);
    let game = fixture.home.read(GAME);
    has(&game, "player_0_button_screenshot\\default=false");
    has(&game, "player_0_body_color_left=702950");
    let again = run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn two_pads_then_one_then_two_disconnects_player_two_and_brings_it_back() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(2), Flags::default());

    run(&fixture, &pads_of(1), Flags::default());

    let game = fixture.home.read(GAME);
    assert!(lines_of(&game, "player_1_connected").is_empty(), "{game}");
    holds_the_layout_of(&fixture, 0);
    let again = run(&fixture, &pads_of(1), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");

    run(&fixture, &pads_of(2), Flags::default());

    holds_the_layout_of(&fixture, 1);
}

#[test]
fn a_games_own_entry_on_a_player_key_is_not_written_over_by_the_layout() {
    let fixture = eden(GAME_LAYOUT);
    fixture.intent_file(
        "emulators/eden.toml",
        "[game.01007300020FA000.\"custom.ini\".Controls]\n\
         player_0_button_a = \"mine\"\n\
         player_1_vibration_enabled = false\n\
         player_1_button_b = { unset = true }\n",
    );

    for _ in 0..2 {
        run(&fixture, &pads_of(2), Flags::default());

        let game = fixture.home.read(GAME);
        has(&game, "player_0_button_a=mine");
        has(&game, "player_1_vibration_enabled=false");
        assert!(lines_of(&game, "player_1_button_b=").is_empty(), "{game}");
        has(&game, &format!("player_1_button_a={}", button(1, 0)));
    }
    let again = run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_motion_the_layout_turns_off_leaves_the_games_file_too() {
    let fixture = eden(GAME_LAYOUT);
    write(&fixture, GAME, OLDER_EMUKEEP);
    fixture.intent_file(
        "emukeep.toml",
        "[layout.switch]\nmotion = \"off\"\n[layout.switch.game.01007300020FA000]\na = \"south\"\n",
    );
    let two = Pads {
        pads: Some(vec![pad(0), pad(1)]),
        docked: true,
    };

    run(&fixture, &two, Flags::default());

    let game = fixture.home.read(GAME);
    assert!(lines_of(&game, "player_1_motion").is_empty(), "{game}");
}

#[test]
fn a_player_with_a_key_twice_in_the_games_file_is_a_warning_and_the_other_is_written() {
    for twice in ["player_1_type=0\n", "player_1_connected=true\n"] {
        let fixture = eden(GAME_LAYOUT);
        run(&fixture, &pads_of(2), Flags::default());
        let held = fixture
            .home
            .read(GAME)
            .replacen("[Controls]\n", &format!("[Controls]\n{twice}"), 1)
            .replace("button:0", "button:9");
        write(&fixture, GAME, &held);

        let report = run(&fixture, &pads_of(2), Flags::default());

        assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
        let warnings = &report.targets[0].warnings;
        assert!(
            warnings.iter().any(|warning| warning
                .starts_with("the layout of player 2 in game 01007300020FA000 is not written for eden: custom.ini:")),
            "{warnings:?}"
        );
        holds_the_layout_of(&fixture, 0);
        assert_eq!(
            lines_of(&fixture.home.read(GAME), "player_1_"),
            lines_of(&held, "player_1_")
        );
    }
}
