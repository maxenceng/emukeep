//! `apply` of layouts and hotkeys on Dolphin's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/dolphin-emu";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: false,
    }
}

fn dolphin(intent: &str) -> Fixture {
    let fixture = machine("dolphin-native", "dolphin", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

#[test]
fn the_default_layouts_are_what_the_dualshock_script_wrote_to_the_fixture() {
    // The fixture's first pads are the script's own result: nothing changes.
    let fixture = dolphin("[layout.gamecube]\n[layout.wii]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
}

#[test]
fn a_control_is_overridden_one_at_a_time_and_the_family_beats_the_layout() {
    let fixture = dolphin(
        "[layout.gamecube]\nz = \"l1\"\n[layout.gamecube.family.playstation]\nstart = \"back\"\n",
    );

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(&format!("{CONFIG}/GCPadNew.ini"));
    assert!(text.contains("Buttons/Z = `Shoulder L`\n"), "{text}");
    assert!(text.contains("Buttons/Start = Back\n"), "{text}");
    assert!(text.contains("Buttons/A = `Button S`\n"), "{text}");
    // The Deck's own pads, players 2 to 4, are not a player of this layout.
    assert!(
        text.contains("[GCPad2]\nDevice = SDL/1/Steam Deck Controller"),
        "{text}"
    );
}

#[test]
fn nintendo_labels_move_the_classic_controllers_faces() {
    let fixture = dolphin("[layout.wii]\nnintendo = \"labels\"\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(&format!("{CONFIG}/WiimoteNew.ini"));
    // A DualShock 4's cross is labelled A by SDL, so the Classic Controller's A is the south button.
    assert!(text.contains("Classic/Buttons/A = `Button S`\n"), "{text}");
}

#[test]
fn the_hotkeys_are_written_to_hotkeys_ini_and_a_second_run_changes_nothing() {
    let fixture = dolphin("[hotkeys]\n");

    let first = run(&fixture, &pads(), Flags::default());
    let second = run(&fixture, &pads(), Flags::default());

    assert_eq!(first.targets[0].status, Status::Written, "{first:?}");
    let text = fixture.home.read(&format!("{CONFIG}/Hotkeys.ini"));
    for line in [
        "Device = SDL/0/PS4 Controller",
        "General/Exit = @(`Back`+`Start`)",
        "General/Toggle Pause = @(`Back`+`Thumb R`)",
        "Save State/Save to Selected Slot = @(`Back`+`Shoulder R`)",
        "Emulation Speed/Disable Emulation Speed Limit = @(`Back`+`Trigger R`)",
    ] {
        assert!(
            text.contains(&format!("{line}\n")),
            "{line} is not in\n{text}"
        );
    }
    assert_eq!(second.targets[0].status, Status::Unchanged, "{second:?}");
}

#[test]
fn a_game_layout_is_a_profile_the_games_file_selects() {
    let fixture = dolphin("[layout.gamecube]\n[layout.gamecube.game.GALE01]\na = \"east\"\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    // The fixture is CRLF, and what is added keeps it.
    let game = fixture
        .home
        .read(".local/share/dolphin-emu/GameSettings/GALE01.ini")
        .replace("\r\n", "\n");
    assert!(
        game.contains("[Controls]\nPadProfile1 = emukeep-gamecube-GALE01\n"),
        "{game}"
    );
    assert!(
        game.contains("[Gecko_Enabled]"),
        "the rest of the file stays"
    );
    let profile = fixture.home.read(&format!(
        "{CONFIG}/Profiles/GCPad/emukeep-gamecube-GALE01.ini"
    ));
    assert!(
        profile.contains("[Profile]\nDevice = SDL/0/PS4 Controller\n"),
        "{profile}"
    );
    assert!(profile.contains("Buttons/A = `Button E`\n"), "{profile}");
}

#[test]
fn with_no_pad_the_layout_is_skipped_with_a_warning_naming_the_target_and_nothing_else_is() {
    let fixture = dolphin("[layout.gamecube]\n");
    let none = Pads {
        pads: Some(Vec::new()),
        docked: false,
    };

    let report = run(&fixture, &none, Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("dolphin")),
        "{report:?}"
    );
}

#[test]
fn a_wii_layout_reading_the_pads_motion_binds_its_accelerometer_and_gyro_and_off_removes_them() {
    let fixture = dolphin("[layout.wii]\nmotion = \"pad\"\n");
    let file = format!("{CONFIG}/WiimoteNew.ini");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(&file);
    let wiimote1 = &text[..text.find("[Wiimote2]").unwrap_or(text.len())];
    assert!(
        wiimote1.contains("IMUAccelerometer/Up = `Accel Up`\n"),
        "{wiimote1}"
    );
    assert!(
        wiimote1.contains("IMUGyroscope/Yaw Right = `Gyro Yaw Right`\n"),
        "{wiimote1}"
    );
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");

    fixture.intent_file("emukeep.toml", "[layout.wii]\nmotion = \"off\"\n");
    run(&fixture, &pads(), Flags::default());
    let text = fixture.home.read(&file);
    let wiimote1 = &text[..text.find("[Wiimote2]").unwrap_or(text.len())];
    assert!(!wiimote1.contains("IMUAccelerometer/"), "{wiimote1}");
    assert!(!wiimote1.contains("IMUGyroscope/"), "{wiimote1}");
    // Only the players written: the other remotes keep theirs.
    assert!(text.contains("IMUAccelerometer/Up"), "{text}");
}
