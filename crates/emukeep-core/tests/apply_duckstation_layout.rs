//! `apply` of layouts and hotkeys on DuckStation's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".local/share/duckstation/settings.ini";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: false,
    }
}

fn duckstation(intent: &str) -> support::doctor::Fixture {
    let fixture = machine("duckstation-native", "duckstation", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

#[test]
fn the_default_layout_is_the_dualshock_scripts_and_the_keyboard_binding_goes() {
    let fixture = duckstation("[layout.ps1]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    assert!(!text.contains("Keyboard/X"), "{text}");
    assert!(text.contains("Cross = SDL-0/FaceSouth\n"), "{text}");
    // PS = analog mode, as the script has it.
    assert!(text.contains("Analog = SDL-0/Guide\n"), "{text}");
    assert!(text.contains("LargeMotor = SDL-0/LargeMotor\n"), "{text}");
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn the_hotkeys_are_the_emudeck_combos_and_the_pause_menu_keeps_no_other_pad_binding() {
    let fixture = duckstation("[hotkeys]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    for line in [
        "PowerOff = SDL-0/Back & SDL-0/Start",
        "OpenPauseMenu = SDL-0/Back & SDL-0/RightStick",
        "SaveSelectedSaveState = SDL-0/Back & SDL-0/RightShoulder",
        "LoadSelectedSaveState = SDL-0/Back & SDL-0/LeftShoulder",
        "SelectNextSaveStateSlot = SDL-0/Start & SDL-0/RightShoulder",
        "SelectPreviousSaveStateSlot = SDL-0/Start & SDL-0/LeftShoulder",
        "ToggleFastForward = SDL-0/Back & SDL-0/+RightTrigger",
    ] {
        assert!(
            text.contains(&format!("{line}\n")),
            "{line} is not in\n{text}"
        );
    }
    // The keyboard bindings of a hotkey are not a player's: they stay.
    assert!(text.contains("TogglePause = Keyboard/Space"), "{text}");
}

#[test]
fn a_game_layout_is_an_input_profile_the_games_file_selects() {
    let fixture = duckstation("[layout.ps1]\n[layout.ps1.game.SLUS-00594]\ncross = \"east\"\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = fixture
        .home
        .read(".local/share/duckstation/gamesettings/SLUS-00594.ini");
    assert!(
        game.contains("InputProfileName = emukeep-ps1-SLUS-00594\n"),
        "{game}"
    );
    assert!(
        game.contains("ResolutionScale = 4"),
        "the rest of the file stays"
    );
    let profile = fixture
        .home
        .read(".local/share/duckstation/inputprofiles/emukeep-ps1-SLUS-00594.ini");
    assert!(profile.contains("Cross = SDL-0/FaceEast\n"), "{profile}");
    assert!(profile.contains("Type = AnalogController\n"), "{profile}");
}

#[test]
fn with_sdl_unavailable_the_layout_is_still_written_by_position() {
    let fixture = duckstation("[layout.ps1]\n");
    let none = Pads {
        pads: None,
        docked: false,
    };

    let report = run(&fixture, &none, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("Cross = SDL-0/FaceSouth\n")
    );
}
