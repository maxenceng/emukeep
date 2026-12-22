//! `apply` of layouts on Cemu's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry};
use support::doctor::{Fixture, snapshot};
use support::hooks::{Drifting, Hooking};
use support::layouts::{Pads, ds4, run, run_with, without_sensors};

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

fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some((0..count).map(ds4).collect()),
        docked: false,
    }
}

fn exists(fixture: &Fixture, index: usize) -> bool {
    fixture
        .home
        .path()
        .join(format!(
            ".config/Cemu/controllerProfiles/controller{index}.xml"
        ))
        .exists()
}

#[test]
fn one_pad_writes_the_gamepad_only() {
    let fixture = cemu("[layout.wiiu]\n");

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(exists(&fixture, 0));
    assert!(!exists(&fixture, 1));
    assert!(report.targets[0].warnings.is_empty(), "{report:?}");
}

#[test]
fn four_pads_write_the_gamepad_and_a_pro_controller_for_each_other_player() {
    let fixture = cemu("[layout.wiiu]\n");

    let report = run(&fixture, &pads_of(4), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .all(|w| !w.contains("player")),
        "{report:?}"
    );
    for index in 0..4 {
        let text = fixture.home.read(&format!(
            ".config/Cemu/controllerProfiles/controller{index}.xml"
        ));
        let kind = if index == 0 {
            "Wii U GamePad"
        } else {
            "Wii U Pro Controller"
        };
        assert!(
            text.contains(&format!("<type>{kind}</type>")),
            "{index}: {text}"
        );
        assert!(
            text.contains(&format!(
                "<uuid>{index}_03008fe54c050000cc09000000006800</uuid>"
            )),
            "{index}: {text}"
        );
    }
    // The Pro Controller numbers its buttons after the GamePad's, with Home at 11: A is east, the
    // d-pad is 12 to 15, the stick clicks 16 and 17 and the sticks 18 to 25.
    let pro = fixture
        .home
        .read(".config/Cemu/controllerProfiles/controller1.xml");
    for (number, code) in [
        (1, "1"),
        (2, "0"),
        (9, "6"),
        (12, "11"),
        (15, "14"),
        (16, "7"),
        (18, "45"),
        (25, "40"),
    ] {
        assert_eq!(button(&pro, number), code, "mapping {number} in\n{pro}");
    }
    assert!(!pro.contains("<mapping>11</mapping>"), "{pro}");
    let again = run(&fixture, &pads_of(4), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_fifth_pad_is_ignored() {
    let fixture = cemu("[layout.wiiu]\n");

    let report = run(&fixture, &pads_of(5), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(exists(&fixture, 3));
    assert!(!exists(&fixture, 4));
}

#[test]
fn a_game_layout_names_a_profile_for_each_player() {
    let fixture = cemu("[layout.wiiu]\n[layout.wiiu.game.00050000101c9500]\na = \"south\"\n");

    let report = run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = fixture
        .home
        .read(".config/Cemu/gameProfiles/00050000101c9500.ini");
    assert!(
        game.contains("controller1 = emukeep-wiiu-00050000101c9500\n"),
        "{game}"
    );
    assert!(
        game.contains("controller2 = emukeep-wiiu-00050000101c9500-2"),
        "{game}"
    );
    let second = fixture
        .home
        .read(".config/Cemu/controllerProfiles/emukeep-wiiu-00050000101c9500-2.xml");
    assert!(
        second.contains("<type>Wii U Pro Controller</type>"),
        "{second}"
    );
    assert_eq!(button(&second, 1), "0", "{second}");
}

#[test]
fn a_layout_file_that_does_not_read_back_as_staged_puts_every_file_back() {
    let fixture = cemu("[layout.wiiu]\n");
    let before = snapshot(fixture.home.path());
    let source = Hooking::new(registry(&fixture), |name, open| {
        if name == "controller0.xml" {
            Drifting::of(open)
        } else {
            open
        }
    });

    let report = run_with(&fixture, &source, &pads(), Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("controller0.xml")),
        "{report:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_dry_run_lists_the_profile_files_the_layout_would_write_and_writes_none() {
    let fixture = cemu("[layout.wiiu]\n");
    let before = snapshot(fixture.home.path());
    let flags = Flags {
        dry_run: true,
        ..Flags::default()
    };

    let report = run(&fixture, &pads_of(2), flags);

    let changes = &report.targets[0].changes;
    assert_eq!(changes.len(), 2, "{report:?}");
    assert!(
        changes
            .iter()
            .all(|c| matches!(c, emukeep_core::apply::Change::Layout { .. })),
        "{report:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_crlf_profile_keeping_its_keyboard_block_is_unchanged_on_a_second_run() {
    let fixture = cemu("[layout.wiiu]\nkeep_keyboard = true\n");
    let keyboard = "\t<controller>\r\n\t\t<api>Keyboard</api>\r\n\t\t<uuid>keyboard</uuid>\r\n\t\t<mappings />\r\n\t</controller>\r\n";
    std::fs::write(
        fixture.home.path().join(PROFILE),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<emulated_controller>\r\n\t<type>Wii U GamePad</type>\r\n{keyboard}</emulated_controller>\r\n"
        ),
    )
    .expect("write the profile");

    let first = run(&fixture, &pads(), Flags::default());
    let again = run(&fixture, &pads(), Flags::default());

    assert_eq!(first.targets[0].status, Status::Written, "{first:?}");
    let text = fixture.home.read(PROFILE);
    assert!(text.contains("<api>Keyboard</api>\r\n"), "{text:?}");
    assert!(!text.contains("\r\r"), "{text:?}");
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_dsu_motion_puts_a_dsu_server_beside_the_pad_and_turns_the_pads_own_motion_off() {
    let fixture = cemu("[layout.wiiu]\nmotion = \"dsu\"\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(PROFILE);
    let dsu = text.find("<api>DSUController</api>").expect("a DSU server");
    let sdl = text.find("<api>SDLController</api>").expect("the pad");
    assert!(dsu < sdl, "{text}");
    assert!(
        text.contains("<ip>127.0.0.1</ip>") && text.contains("<port>26760</port>"),
        "{text}"
    );
    assert!(
        text[sdl..].contains("<motion>false</motion>"),
        "the pad's own motion is off: {text}"
    );
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");

    // Off drops the server and leaves the pad's motion off.
    fixture.intent_file("emukeep.toml", "[layout.wiiu]\nmotion = \"off\"\n");
    run(&fixture, &pads(), Flags::default());
    let text = fixture.home.read(PROFILE);
    assert!(!text.contains("DSUController"), "{text}");
    assert!(text.contains("<motion>false</motion>"), "{text}");
}

#[test]
fn a_pad_with_no_sensor_keeps_the_motion_the_profile_had_with_a_warning_naming_the_target() {
    let fixture = cemu("[layout.wiiu]\nmotion = \"dsu\"\n");
    run(&fixture, &pads(), Flags::default());
    fixture.intent_file("emukeep.toml", "[layout.wiiu]\n");
    let sensorless = Pads {
        pads: Some(vec![without_sensors(ds4(0))]),
        docked: false,
    };

    let report = run(&fixture, &sensorless, Flags::default());

    let text = fixture.home.read(PROFILE);
    assert!(text.contains("<api>DSUController</api>"), "{text}");
    assert!(
        report.targets[0].warnings.iter().any(|w| w
            .contains("no motion sensor SDL can read: the wiiu motion of cemu is left as it is")),
        "{report:?}"
    );
    // The rest of the layout is still written.
    assert!(text.contains("<api>SDLController</api>"), "{text}");
}
