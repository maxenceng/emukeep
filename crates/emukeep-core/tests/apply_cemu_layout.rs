//! `apply` of layouts on Cemu's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const PROFILE: &str = ".config/Cemu/controllerProfiles/controller0.xml";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: false,
    }
}

fn cemu(intent: &str) -> Fixture {
    let fixture = machine("cemu-native", "cemu", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

/// The `<button>` code Cemu is given for the mapping `number`.
fn button(text: &str, number: u8) -> String {
    let at = text
        .find(&format!("<mapping>{number}</mapping>"))
        .unwrap_or_else(|| panic!("no mapping {number} in\n{text}"));
    let rest = &text[at..];
    let from = rest.find("<button>").expect("a button") + "<button>".len();
    let to = rest.find("</button>").expect("a button end");
    rest[from..to].to_owned()
}

#[test]
fn the_default_layout_is_the_profile_the_dualshock_script_writes_and_a_second_run_changes_nothing()
{
    let fixture = cemu("[layout.wiiu]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(PROFILE);
    assert!(
        text.contains("<uuid>0_03008fe54c050000cc09000000006800</uuid>"),
        "{text}"
    );
    assert!(text.contains("<motion>true</motion>"), "{text}");
    assert!(text.contains("<rumble>0</rumble>"), "{text}");
    // Nintendo positions, as the script's table has them: A = east (1), B = south (0), X = north
    // (3), Y = west (2), L/R = the shoulders, ZL/ZR = the triggers, + = start, - = back.
    let expected = [
        (1, "1"),
        (2, "0"),
        (3, "3"),
        (4, "2"),
        (5, "9"),
        (6, "10"),
        (7, "42"),
        (8, "43"),
        (9, "6"),
        (10, "4"),
        (11, "11"),
        (14, "14"),
        (15, "7"),
        (16, "8"),
        (17, "45"),
        (18, "39"),
        (19, "44"),
        (20, "38"),
        (21, "47"),
        (22, "41"),
        (23, "46"),
        (24, "40"),
    ];
    for (number, code) in expected {
        assert_eq!(button(&text, number), code, "mapping {number} in\n{text}");
    }
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn with_no_pad_the_layout_is_skipped_with_a_warning_naming_the_target() {
    let fixture = cemu("[layout.wiiu]\n");
    let before = fixture.home.read(PROFILE);
    let none = Pads {
        pads: None,
        docked: false,
    };

    let report = run(&fixture, &none, Flags::default());

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("cemu")),
        "{report:?}"
    );
    assert_eq!(fixture.home.read(PROFILE), before);
}

#[test]
fn a_game_layout_is_a_named_profile_the_games_profile_selects() {
    let fixture = cemu("[layout.wiiu]\n[layout.wiiu.game.00050000101c9500]\na = \"south\"\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = fixture
        .home
        .read(".config/Cemu/gameProfiles/00050000101c9500.ini");
    assert!(
        game.contains("controller1 = emukeep-wiiu-00050000101c9500"),
        "{game}"
    );
    assert!(game.contains("accurateShaderMul = true"), "the rest stays");
    let profile = fixture
        .home
        .read(".config/Cemu/controllerProfiles/emukeep-wiiu-00050000101c9500.xml");
    assert_eq!(button(&profile, 1), "0", "{profile}");
}

#[test]
fn a_second_player_is_not_written_and_the_run_says_so() {
    let fixture = cemu("[layout.wiiu]\n");
    let two = Pads {
        pads: Some(vec![ds4(0), ds4(1)]),
        docked: false,
    };

    let report = run(&fixture, &two, Flags::default());

    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("player 2")),
        "{report:?}"
    );
}
