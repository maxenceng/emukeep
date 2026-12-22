//! `apply` of layouts and hotkeys on RetroArch's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/retroarch/retroarch.cfg";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: false,
    }
}

/// The fixture machine with the SDL2 joypad driver, as EmuDeck sets it, and the keyboard
/// bindings RetroArch starts with.
fn retroarch(intent: &str) -> Fixture {
    let fixture = machine("retroarch-native", "retroarch", "");
    fixture.intent_file("emukeep.toml", intent);
    let path = fixture.home.path().join(CONFIG);
    let text = std::fs::read_to_string(&path).expect("read the config");
    let text = text.replace(
        "input_player1_a_btn = \"0\"\n",
        "input_joypad_driver = \"sdl2\"\ninput_player1_a = \"x\"\ninput_player1_a_btn = \"0\"\ninput_exit_emulator = \"escape\"\n",
    );
    std::fs::write(path, text).expect("write the config");
    fixture
}

#[test]
fn the_retropad_is_bound_by_sdl2_button_number_and_the_players_keyboard_key_is_cleared() {
    let fixture = retroarch("[layout.retropad]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    for line in [
        // Nintendo positions: the RetroPad's A is the button on the right.
        "input_player1_a_btn = \"1\"",
        "input_player1_b_btn = \"0\"",
        "input_player1_x_btn = \"3\"",
        "input_player1_y_btn = \"2\"",
        "input_player1_a = \"nul\"",
        "input_player1_l_btn = \"9\"",
        "input_player1_l2_axis = \"+4\"",
        "input_player1_l2_btn = \"nul\"",
        "input_player1_up_btn = \"11\"",
        "input_player1_select_btn = \"4\"",
        "input_player1_l_x_minus_axis = \"-0\"",
        "input_player1_r_y_plus_axis = \"+3\"",
        "input_player1_joypad_index = \"0\"",
    ] {
        assert!(text.contains(line), "{line} is not in\n{text}");
    }
    assert!(!text.contains("input_player1_a = \"x\""), "{text}");
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn keep_keyboard_leaves_the_keyboard_key() {
    let fixture = retroarch("[layout.retropad]\nkeep_keyboard = true\n");

    run(&fixture, &pads(), Flags::default());

    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("input_player1_a = \"x\"")
    );
}

#[test]
fn the_hotkeys_are_the_enable_button_and_one_input_each() {
    let fixture = retroarch("[hotkeys]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    for line in [
        "input_enable_hotkey_btn = \"4\"",
        "input_exit_emulator_btn = \"6\"",
        "input_menu_toggle_btn = \"8\"",
        "input_save_state_btn = \"10\"",
        "input_load_state_btn = \"9\"",
        "input_toggle_fast_forward_axis = \"+5\"",
        // Options + R1 is not the enable button and one input: EmuDeck's RetroArch has the d-pad.
        "input_state_slot_increase_btn = \"14\"",
        "input_state_slot_decrease_btn = \"13\"",
    ] {
        assert!(text.contains(line), "{line} is not in\n{text}");
    }
    // A keyboard hotkey is not a player's binding.
    assert!(text.contains("input_exit_emulator = \"escape\""), "{text}");
}

#[test]
fn another_joypad_driver_skips_the_layout_with_a_warning_and_writes_nothing() {
    let fixture = retroarch("[layout.retropad]\n");
    let path = fixture.home.path().join(CONFIG);
    let text = std::fs::read_to_string(&path).expect("read");
    std::fs::write(&path, text.replace("\"sdl2\"", "\"udev\"")).expect("write");
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("joypad driver"))
    );
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_game_with_an_override_file_gets_its_layout_there_and_one_without_is_warned_about() {
    let fixture = retroarch(
        "[layout.retropad]\n[layout.retropad.game.\"Crash Bandicoot\"]\na = \"south\"\n\
         [layout.retropad.game.Elsewhere]\na = \"south\"\n",
    );
    let game = ".config/retroarch/config/Beetle PSX HW/Crash Bandicoot.cfg";

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        fixture
            .home
            .read(game)
            .contains("input_player1_a_btn = \"0\"")
    );
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("`Elsewhere`")),
        "{report:?}"
    );
}

#[test]
fn with_no_pad_the_layout_is_still_written_by_position() {
    let fixture = retroarch("[layout.retropad]\n");
    let none = Pads {
        pads: Some(Vec::new()),
        docked: false,
    };

    let report = run(&fixture, &none, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("input_player1_joypad_index = \"0\"")
    );
}
