//! `apply` of layouts and hotkeys on PCSX2's fixture homes, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/PCSX2/inis/PCSX2.ini";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: false,
    }
}

fn pcsx2(intent: &str) -> support::doctor::Fixture {
    let fixture = machine("pcsx2-native", "pcsx2", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

/// The fixture's `[Pad1]` with a keyboard binding beside the pad's, as EmuDeck leaves it.
fn with_keyboard(fixture: &support::doctor::Fixture) {
    let path = fixture.home.path().join(CONFIG);
    let text = std::fs::read_to_string(&path).expect("read the config");
    let text = text.replacen(
        "Up = SDL-0/DPadUp\n",
        "Up = Keyboard/Up\nUp = SDL-0/DPadUp\nCross = Keyboard/X\nCross = SDL-1/A\nAnalog = Pointer-0/Button1\n",
        1,
    );
    std::fs::write(path, text).expect("write the config");
}

#[test]
fn the_default_layout_is_what_the_dualshock_script_wrote_to_the_fixture() {
    // The fixture is the script's own result for a DualShock 4, with a second pad bound: with
    // one connected nothing changes but that the second player is unplugged.
    let fixture = pcsx2("[layout.ps2]\n");
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        before.replacen("[Pad2]\nType = DualShock2", "[Pad2]\nType = None", 1)
    );
}

#[test]
fn keyboard_and_mouse_bindings_of_the_player_are_removed_and_the_pad_replaces_the_rest() {
    let fixture = pcsx2("[layout.ps2]\n");
    with_keyboard(&fixture);

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    assert!(!text.contains("Keyboard/Up"), "{text}");
    assert!(!text.contains("Keyboard/X"), "{text}");
    assert!(!text.contains("Pointer-0"), "{text}");
    assert!(!text.contains("SDL-1/A"), "{text}");
    assert!(text.contains("Cross = SDL-0/FaceSouth\n"), "{text}");
    assert_eq!(text.matches("\nCross = ").count(), 2, "Pad1 and Pad2 each");
}

#[test]
fn keep_keyboard_leaves_them() {
    let fixture = pcsx2("[layout.ps2]\nkeep_keyboard = true\n");
    with_keyboard(&fixture);

    run(&fixture, &pads(), Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(
        text.contains("Up = Keyboard/Up\nUp = SDL-0/DPadUp\n"),
        "{text}"
    );
    assert!(
        text.contains("Cross = Keyboard/X\nCross = SDL-0/FaceSouth\n"),
        "{text}"
    );
}

#[test]
fn the_hotkeys_are_written_as_the_emudeck_combos_and_a_second_run_changes_nothing() {
    let fixture = pcsx2("[hotkeys]\nquit = [\"back\", \"guide\"]\n");

    let first = run(&fixture, &pads(), Flags::default());
    let after_first = fixture.home.read(CONFIG);
    let second = run(&fixture, &pads(), Flags::default());

    assert_eq!(first.targets[0].status, Status::Written, "{first:?}");
    assert!(
        after_first.contains("ShutdownVM = SDL-0/Back & SDL-0/Guide\n"),
        "{after_first}"
    );
    assert!(after_first.contains("OpenPauseMenu = SDL-0/Back & SDL-0/RightStick\n"));
    assert!(
        !after_first.contains("OpenPauseMenu = SDL-0/Guide"),
        "an extra PS binding is a native entry"
    );
    assert_eq!(second.targets[0].status, Status::Unchanged, "{second:?}");
    assert_eq!(fixture.home.read(CONFIG), after_first);
}

#[test]
fn with_no_pad_listed_the_layout_is_still_written_by_position() {
    let fixture = pcsx2("[layout.ps2]\n");
    with_keyboard(&fixture);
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

#[test]
fn a_game_layout_is_a_named_input_profile_the_games_file_selects() {
    let fixture = pcsx2(
        "[layout.ps2]\n[layout.ps2.game.SLUS-21269_28703748]\ncross = \"east\"\ncircle = \"south\"\n",
    );
    let game = ".config/PCSX2/gamesettings/SLUS-21269_28703748.ini";
    let profile = ".config/PCSX2/inputprofiles/emukeep-ps2-SLUS-21269_28703748.ini";

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let settings = fixture.home.read(game);
    assert!(
        settings.contains("[EmuCore]\nInputProfileName = emukeep-ps2-SLUS-21269_28703748\n"),
        "{settings}"
    );
    assert!(
        settings.contains("upscale_multiplier = 2"),
        "the rest of the file stays"
    );
    let profile = fixture.home.read(profile);
    assert!(profile.contains("[Pad1]\n"), "{profile}");
    assert!(profile.contains("Cross = SDL-0/FaceEast\n"), "{profile}");
    assert!(profile.contains("Circle = SDL-0/FaceSouth\n"), "{profile}");
    // The global layout is the system's.
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("Cross = SDL-0/FaceSouth\n")
    );
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_id_that_is_not_a_pcsx2_one_is_refused_when_the_intent_loads() {
    let fixture = pcsx2("[layout.ps2.game.nonsense]\ncross = \"east\"\n");

    let report = fixture.examine();

    let intent = format!("{:?}", report.intent());
    assert!(intent.contains("nonsense"), "{intent}");
    assert!(
        intent.contains("<SERIAL>_<CRC>") || intent.contains("SERIAL"),
        "{intent}"
    );
}
