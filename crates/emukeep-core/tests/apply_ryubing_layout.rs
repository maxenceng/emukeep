//! `apply` of layouts on Ryubing's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/Ryujinx/Config.json";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: true,
    }
}

fn ryubing(intent: &str) -> Fixture {
    let fixture = machine("ryubing-native", "ryubing", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

#[test]
fn the_default_layout_writes_the_buttons_the_dualshock_script_wrote_with_sdl_labels() {
    // The fixture's first pad is the script's: the buttons are as they were, the id is the pad's.
    let fixture = ryubing("[layout.switch]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    // Nintendo positions on a pad SDL labels like an Xbox one: the Switch's A is the east button,
    // which that pad labels B.
    for line in [
        "\"button_x\": \"Y\"",
        "\"button_b\": \"A\"",
        "\"button_y\": \"X\"",
        "\"button_a\": \"B\"",
        "\"button_l\": \"LeftShoulder\"",
        "\"button_zl\": \"LeftTrigger\"",
        "\"button_minus\": \"Minus\"",
        "\"button_plus\": \"Plus\"",
        "\"dpad_up\": \"DpadUp\"",
        "\"controller_type\": \"ProController\"",
        "\"id\": \"0-00000003-054c-0000-cc09-000000006800\"",
    ] {
        assert!(text.contains(line), "{line} is not in\n{text}");
    }
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_second_player_gets_an_item_of_their_own() {
    let fixture = ryubing("[layout.switch]\n");
    let two = Pads {
        pads: Some(vec![ds4(0), ds4(1)]),
        docked: true,
    };

    run(&fixture, &two, Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(text.contains("\"player_index\": \"Player2\""), "{text}");
    assert!(
        text.contains("\"id\": \"1-00000003-054c-0000-cc09-000000006800\""),
        "{text}"
    );
    let again = run(&fixture, &two, Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_layout_is_the_games_own_input_list() {
    let fixture =
        ryubing("[layout.switch]\n[layout.switch.game.01007300020fa000]\na = \"south\"\n");
    let game = ".config/Ryujinx/games/01007300020fa000/Config.json";

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(game);
    assert!(
        text.contains("\"use_input_global_config\": false"),
        "{text}"
    );
    // The Switch's A is now the south button, which the pad labels A.
    assert!(text.contains("\"button_a\": \"A\""), "{text}");
}

#[test]
fn undocked_with_the_decks_own_pad_the_type_is_handheld() {
    let fixture = ryubing("[layout.switch]\n");
    let mut deck = ds4(0);
    deck.vendor = 0x28de;
    deck.product = 0x1205;
    let undocked = Pads {
        pads: Some(vec![deck]),
        docked: false,
    };

    run(&fixture, &undocked, Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(text.contains("\"controller_type\": \"Handheld\""), "{text}");
    assert!(text.contains("\"player_index\": \"Handheld\""), "{text}");
}

#[test]
fn with_no_pad_the_layout_is_skipped_with_a_warning_naming_the_target() {
    let fixture = ryubing("[layout.switch]\n");
    let before = fixture.home.read(CONFIG);
    let none = Pads {
        pads: None,
        docked: true,
    };

    let report = run(&fixture, &none, Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("ryubing")),
        "{report:?}"
    );
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_keyboard_item_for_player_one_is_given_what_a_pads_item_needs() {
    let fixture = ryubing("[layout.switch]\n");
    let path = fixture.home.path().join(CONFIG);
    let text = std::fs::read_to_string(&path).expect("the config");
    let from = text
        .find("      \"deadzone_left\"")
        .expect("the pad settings");
    let to = text.find("      \"led\": {").expect("the led settings");
    let keyboard = format!("{}{}", &text[..from], &text[to..]).replace(
        "\"backend\": \"GamepadSDL3\"",
        "\"backend\": \"WindowKeyboard\"",
    );
    std::fs::write(&path, &keyboard).expect("write the keyboard item");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    for line in [
        "\"backend\": \"GamepadSDL3\"",
        "\"range_left\": 1",
        "\"deadzone_left\": 0.1",
        "\"trigger_threshold\": 0.5",
        "\"motion_backend\": \"GamepadDriver\"",
        "\"enable_rumble\": false",
    ] {
        assert!(text.contains(line), "{line} is not in\n{text}");
    }
    assert_eq!(text.matches("\"player_index\": \"Player1\"").count(), 1);
}

#[test]
fn a_dsu_motion_reads_emudecks_gyro_server_and_off_turns_motion_off() {
    let fixture = ryubing("[layout.switch]\nmotion = \"dsu\"\n");

    run(&fixture, &pads(), Flags::default());

    let text = fixture.home.read(CONFIG);
    for line in [
        "\"motion_backend\": \"CemuHook\"",
        "\"dsu_server_host\": \"127.0.0.1\"",
        "\"dsu_server_port\": 26760",
        "\"enable_motion\": true",
    ] {
        assert!(text.contains(line), "{line} is not in\n{text}");
    }
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");

    fixture.intent_file("emukeep.toml", "[layout.switch]\nmotion = \"off\"\n");
    run(&fixture, &pads(), Flags::default());
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("\"enable_motion\": false"),
        "motion is off"
    );
}
