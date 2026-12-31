//! `apply` on Dolphin's fixture home: every player written is plugged in, and a player whose pad
//! has gone is unplugged.

mod support;

use emukeep_core::apply::{self, Change, Status};
use emukeep_core::doctor::{Feature, Gate, Targets};
use support::apply::{Flags, machine, registry};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const MAIN: &str = ".config/dolphin-emu/Dolphin.ini";
const WIIMOTE: &str = ".config/dolphin-emu/WiimoteNew.ini";

fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some((0..count).map(ds4).collect()),
        docked: false,
    }
}

fn dolphin(intent: &str) -> Fixture {
    let fixture = machine("dolphin-native", "dolphin", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

/// The value of `key` under `[section]` of `file`, when it is there.
fn value(fixture: &Fixture, file: &str, section: &str, key: &str) -> Option<String> {
    let text = fixture.home.read(file).replace("\r\n", "\n");
    let from = text.find(&format!("[{section}]\n"))?;
    let body = &text[from + section.len() + 3..];
    let body = &body[..body.find("\n[").map_or(body.len(), |at| at + 1)];
    body.lines()
        .find_map(|line| line.strip_prefix(&format!("{key} = ")))
        .map(str::to_owned)
}

fn ports(fixture: &Fixture) -> Vec<Option<String>> {
    (0..4)
        .map(|n| value(fixture, MAIN, "Core", &format!("SIDevice{n}")))
        .collect()
}

fn sources(fixture: &Fixture) -> Vec<Option<String>> {
    (1..=4)
        .map(|n| value(fixture, WIIMOTE, &format!("Wiimote{n}"), "Source"))
        .collect()
}

fn are(values: &[&str]) -> Vec<Option<String>> {
    values
        .iter()
        .map(|v| (!v.is_empty()).then(|| (*v).to_owned()))
        .collect()
}

#[test]
fn every_player_written_is_plugged_in_and_those_whose_pad_has_gone_are_unplugged() {
    let fixture = dolphin("[layout.gamecube]\n[layout.wii]\nkeep_keyboard = false\n");

    run(&fixture, &pads_of(4), Flags::default());

    assert_eq!(ports(&fixture), are(&["6", "6", "6", "6"]));
    assert_eq!(sources(&fixture), are(&["", "1", "1", "1"]));

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(ports(&fixture), are(&["6", "0", "0", "0"]));
    assert_eq!(sources(&fixture), are(&["", "0", "0", "0"]));

    run(&fixture, &pads_of(3), Flags::default());

    assert_eq!(ports(&fixture), are(&["6", "6", "6", "0"]));
    assert_eq!(sources(&fixture), are(&["", "1", "1", "0"]));
}

const GCPAD: &str = ".config/dolphin-emu/GCPadNew.ini";
const BOTH: &str = "[layout.gamecube]\n[layout.wii]\n";

fn replace(fixture: &Fixture, file: &str, from: &str, to: &str) {
    let path = fixture.home.path().join(file);
    let text = fixture.home.read(file);
    assert!(text.contains(from), "{from:?} is not in\n{text}");
    std::fs::write(path, text.replacen(from, to, 1)).expect("write the config");
}

fn files(fixture: &Fixture) -> [String; 3] {
    [MAIN, GCPAD, WIIMOTE].map(|file| fixture.home.read(file))
}

#[test]
fn a_special_device_in_a_port_and_a_real_wii_remote_stay_whether_their_pad_is_there_or_not() {
    for count in [1, 2] {
        let fixture = dolphin(BOTH);
        replace(&fixture, MAIN, "SIDevice1 = 0", "SIDevice1 = 12");
        replace(
            &fixture,
            WIIMOTE,
            "[Wiimote2]\n",
            "[Wiimote2]\nSource = 2\n",
        );

        run(&fixture, &pads_of(count), Flags::default());

        assert_eq!(ports(&fixture)[1], Some("12".to_owned()), "{count}");
        assert_eq!(sources(&fixture)[1], Some("2".to_owned()), "{count}");
    }
}

#[test]
fn a_keyboard_and_a_mixed_player_are_left_byte_for_byte() {
    // The fixture's players 2 to 4 bind the pointer of another device beside the pad.
    for (from, to) in [
        (
            "Device = SDL/1/Steam Deck Controller",
            "Device = XInput2/0/Virtual core pointer",
        ),
        (
            "Buttons/A = `Button E`\n",
            "Buttons/A = `XInput2/0/Virtual core keyboard:x`|`Button E`\n",
        ),
    ] {
        let fixture = dolphin(BOTH);
        replace(&fixture, MAIN, "SIDevice1 = 0", "SIDevice1 = 6");
        replace(
            &fixture,
            WIIMOTE,
            "[Wiimote2]\n",
            "[Wiimote2]\nSource = 1\n",
        );
        let gamepad = fixture.home.read(GCPAD);
        let second = gamepad.find("[GCPad2]").expect("the second pad");
        assert!(gamepad[second..].contains(from), "{from}");
        let changed = format!(
            "{}{}",
            &gamepad[..second],
            gamepad[second..].replacen(from, to, 1)
        );
        std::fs::write(fixture.home.path().join(GCPAD), changed).expect("write the config");
        let before = files(&fixture);

        run(&fixture, &pads_of(1), Flags::default());

        let after = files(&fixture);
        assert_eq!(ports(&fixture)[1], Some("6".to_owned()), "{to}");
        assert_eq!(
            sources(&fixture)[1],
            Some("1".to_owned()),
            "the pointer is another device"
        );
        assert_eq!(after[0], before[0]);
    }
}

#[test]
fn with_no_pad_and_with_pads_that_could_not_be_listed_no_player_is_unplugged() {
    for none in [Some(Vec::new()), None] {
        let fixture = dolphin(BOTH);
        run(&fixture, &pads_of(2), Flags::default());
        let before = files(&fixture);
        let none = Pads {
            pads: none,
            docked: false,
        };

        run(&fixture, &none, Flags::default());

        assert_eq!(files(&fixture), before);
    }
}

#[test]
fn only_the_controllers_of_a_named_system_are_unplugged() {
    for (intent, expected_ports, expected_source) in [
        ("[layout.gamecube]\n", "0", "1"),
        ("[layout.wii]\n", "6", "0"),
        ("[hotkeys]\n", "6", "1"),
        ("", "6", "1"),
    ] {
        let fixture = dolphin("[layout.gamecube]\n[layout.wii]\n");
        run(&fixture, &pads_of(2), Flags::default());
        fixture.intent_file("emukeep.toml", intent);

        run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(
            ports(&fixture)[1],
            Some(expected_ports.to_owned()),
            "{intent}"
        );
        assert_eq!(
            sources(&fixture)[1],
            Some(expected_source.to_owned()),
            "{intent}"
        );
    }
}

#[test]
fn a_second_run_writes_nothing_and_the_report_names_each_controller() {
    let fixture = dolphin(BOTH);
    run(&fixture, &pads_of(2), Flags::default());
    let unplugged = |system: &str| Change::Unplugged {
        player: 2,
        system: system.to_owned(),
        game: None,
    };
    let dry = Flags {
        dry_run: true,
        force: false,
    };
    let before = files(&fixture);

    let planned = run(&fixture, &pads_of(1), dry);

    assert_eq!(files(&fixture), before);
    let done = run(&fixture, &pads_of(1), Flags::default());
    for report in [&planned, &done] {
        for system in ["gamecube", "wii"] {
            assert!(
                report.targets[0].changes.contains(&unplugged(system)),
                "{report:?}"
            );
        }
    }
    let again = run(&fixture, &pads_of(1), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
    assert!(again.targets[0].changes.is_empty(), "{again:?}");
}

#[test]
fn an_apply_that_only_unplugs_tells_dolphin_ini_as_a_file_to_back_up() {
    let fixture = dolphin("[layout.gamecube]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let registry = registry(&fixture);
    let report = fixture.examine_with(&registry);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };

    let writes = apply::writes(intent, &registry, &pads_of(1), None, "dolphin").expect("staged");

    assert!(
        writes.files.contains(&fixture.home.path().join(MAIN)),
        "{writes:?}"
    );
}

#[test]
fn a_port_that_cannot_be_read_is_a_warning_and_the_bindings_are_written() {
    let fixture = dolphin("[layout.gamecube]\na = \"west\"\n");
    let text = fixture.home.read(MAIN);
    let twice = text.replacen("[Core]\n", "[Core]\nSIDevice0 = 6\nSIDevice0 = 6\n", 1);
    assert_ne!(twice, text);
    std::fs::write(fixture.home.path().join(MAIN), twice).expect("write");

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|warning| warning.starts_with("player 1 of dolphin is not plugged in: ")),
        "{report:?}"
    );
}

#[test]
fn a_port_or_remote_the_intent_sets_is_left_to_it_with_two_pads_and_with_one() {
    for (port, source) in [("6", "1"), ("0", "0"), ("12", "2")] {
        let fixture = dolphin("[layout.gamecube]\n[layout.wii]\n");
        fixture.intent_file(
            "emulators/dolphin.toml",
            &format!(
                "[\"Dolphin.ini\".Core]\nSIDevice1 = {port}\n[\"WiimoteNew.ini\".Wiimote2]\nSource = {source}\n"
            ),
        );

        for (count, third) in [(1, "0"), (3, "6"), (2, "0"), (1, "0")] {
            let dry = Flags {
                dry_run: true,
                force: false,
            };
            for flags in [dry, Flags::default()] {
                let report = run(&fixture, &pads_of(count), flags);
                assert!(
                    !report.targets[0]
                        .changes
                        .iter()
                        .any(|change| matches!(change, Change::Unplugged { player: 2, .. })),
                    "{report:?}"
                );
            }
            assert_eq!(ports(&fixture)[1].as_deref(), Some(port), "{count} pads");
            assert_eq!(
                sources(&fixture)[1].as_deref(),
                Some(source),
                "{count} pads"
            );
            assert_eq!(ports(&fixture)[2].as_deref().unwrap_or("0"), third);
            let again = run(&fixture, &pads_of(count), Flags::default());
            assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
        }
    }
}
