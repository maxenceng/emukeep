//! `apply` on PCSX2's and DuckStation's fixture homes after a pad has gone: the pad section of
//! the player becomes `Type = None`, the default of player 2 in both.

mod support;

use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

/// One emulator: its fixture home, its config, its system and the `Type` its layout writes.
struct Emulator {
    home: &'static str,
    name: &'static str,
    config: &'static str,
    system: &'static str,
    kind: &'static str,
    game: &'static str,
    profile: &'static str,
}

const PCSX2: Emulator = Emulator {
    home: "pcsx2-native",
    name: "pcsx2",
    config: ".config/PCSX2/inis/PCSX2.ini",
    system: "ps2",
    kind: "DualShock2",
    game: "SLUS-21269_28703748",
    profile: ".config/PCSX2/inputprofiles/emukeep-ps2-SLUS-21269_28703748.ini",
};

const DUCKSTATION: Emulator = Emulator {
    home: "duckstation-native",
    name: "duckstation",
    config: ".local/share/duckstation/settings.ini",
    system: "ps1",
    kind: "AnalogController",
    game: "SCUS-94163",
    profile: ".local/share/duckstation/inputprofiles/emukeep-ps1-SCUS-94163.ini",
};

fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some((0..count).map(ds4).collect()),
        docked: false,
    }
}

impl Emulator {
    fn with(&self, intent: &str) -> Fixture {
        let fixture = machine(self.home, self.name, "");
        fixture.intent_file("emukeep.toml", intent);
        fixture
    }

    fn layout(&self) -> String {
        format!("[layout.{}]\n", self.system)
    }

    /// The `Type` of `[Pad<pad>]` in `file`.
    fn kind_of(&self, fixture: &Fixture, file: &str, pad: usize) -> String {
        let text = fixture.home.read(file).replace("\r\n", "\n");
        let section = &text[text.find(&format!("[Pad{pad}]\n")).expect("the pad")..];
        section
            .lines()
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .find_map(|line| line.strip_prefix("Type = "))
            .unwrap_or_default()
            .to_owned()
    }
}

fn unplugged(changes: &[Change]) -> Vec<(usize, Option<String>)> {
    changes
        .iter()
        .filter_map(|change| match change {
            Change::Unplugged { player, game, .. } => Some((*player, game.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_player_whose_pad_has_gone_is_set_to_none_and_has_the_type_back_with_the_pad() {
    for emulator in [PCSX2, DUCKSTATION] {
        let fixture = emulator.with(&emulator.layout());
        run(&fixture, &pads_of(4), Flags::default());

        let report = run(&fixture, &pads_of(1), Flags::default());

        for pad in 2..=4 {
            assert_eq!(emulator.kind_of(&fixture, emulator.config, pad), "None");
        }
        assert_eq!(
            emulator.kind_of(&fixture, emulator.config, 1),
            emulator.kind
        );
        assert_eq!(
            unplugged(&report.targets[0].changes),
            [(2, None), (3, None), (4, None)],
            "{report:?}"
        );
        let again = run(&fixture, &pads_of(1), Flags::default());
        assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
        run(&fixture, &pads_of(2), Flags::default());
        assert_eq!(
            emulator.kind_of(&fixture, emulator.config, 2),
            emulator.kind
        );
    }
}

#[test]
fn a_keyboard_and_a_mixed_player_are_left_byte_for_byte() {
    for emulator in [PCSX2, DUCKSTATION] {
        for line in ["Cross = Keyboard/X\n", "Macro1 = Pointer-0/Button1\n"] {
            let fixture = emulator.with(&emulator.layout());
            run(&fixture, &pads_of(2), Flags::default());
            let text = fixture.home.read(emulator.config);
            let mixed = text.replacen("[Pad2]\n", &format!("[Pad2]\n{line}"), 1);
            assert_ne!(mixed, text);
            std::fs::write(fixture.home.path().join(emulator.config), &mixed).expect("write");

            run(&fixture, &pads_of(1), Flags::default());

            assert_eq!(fixture.home.read(emulator.config), mixed, "{line}");
        }
    }
}

#[test]
fn a_keyboard_alone_is_left_too() {
    for emulator in [PCSX2, DUCKSTATION] {
        let fixture = emulator.with(&emulator.layout());
        run(&fixture, &pads_of(2), Flags::default());
        let text = fixture.home.read(emulator.config);
        let from = text.find("[Pad2]\n").expect("the second pad");
        let to = from
            + text[from + 1..]
                .find("\n[")
                .map_or(text.len() - from, |at| at + 2);
        let keyboard = format!(
            "{}[Pad2]\nType = {}\nCross = Keyboard/X\n\n{}",
            &text[..from],
            emulator.kind,
            &text[to..]
        );
        std::fs::write(fixture.home.path().join(emulator.config), &keyboard).expect("write");

        run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(
            emulator.kind_of(&fixture, emulator.config, 2),
            emulator.kind
        );
    }
}

#[test]
fn with_no_pad_and_with_a_system_not_named_no_player_is_unplugged() {
    for emulator in [PCSX2, DUCKSTATION] {
        let fixture = emulator.with(&emulator.layout());
        run(&fixture, &pads_of(2), Flags::default());
        for none in [Some(Vec::new()), None] {
            let none = Pads {
                pads: none,
                docked: false,
            };
            run(&fixture, &none, Flags::default());
            assert_eq!(
                emulator.kind_of(&fixture, emulator.config, 2),
                emulator.kind
            );
        }
        for intent in ["[hotkeys]\n", ""] {
            fixture.intent_file("emukeep.toml", intent);
            run(&fixture, &pads_of(1), Flags::default());
            assert_eq!(
                emulator.kind_of(&fixture, emulator.config, 2),
                emulator.kind
            );
        }
    }
}

#[test]
fn the_input_profile_of_a_game_with_a_layout_of_its_own_is_unplugged_too() {
    for emulator in [PCSX2, DUCKSTATION] {
        let intent = format!(
            "{}[layout.{}.game.{}]\ncross = \"east\"\ncircle = \"south\"\n",
            emulator.layout(),
            emulator.system,
            emulator.game
        );
        let fixture = emulator.with(&intent);
        run(&fixture, &pads_of(2), Flags::default());
        assert_eq!(
            emulator.kind_of(&fixture, emulator.profile, 2),
            emulator.kind
        );

        let report = run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(emulator.kind_of(&fixture, emulator.profile, 2), "None");
        run(&fixture, &pads_of(2), Flags::default());
        assert_eq!(
            emulator.kind_of(&fixture, emulator.profile, 2),
            emulator.kind
        );
        assert!(
            unplugged(&report.targets[0].changes).contains(&(2, Some(emulator.game.to_owned()))),
            "{report:?}"
        );
    }
}

#[test]
fn a_light_gun_on_the_mouse_is_left_with_the_lines_of_the_pad_that_was_there() {
    for (emulator, kind) in [(PCSX2, "Guitar"), (DUCKSTATION, "GunCon")] {
        let fixture = emulator.with(&emulator.layout());
        run(&fixture, &pads_of(2), Flags::default());
        let text = fixture.home.read(emulator.config);
        let gun = text.replacen(
            &format!("[Pad2]\nType = {}\n", emulator.kind),
            &format!("[Pad2]\nType = {kind}\nTrigger = Pointer-0/LeftButton\n"),
            1,
        );
        assert_ne!(gun, text);
        std::fs::write(fixture.home.path().join(emulator.config), &gun).expect("write");

        run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(fixture.home.read(emulator.config), gun);
    }
}

#[test]
fn a_pad_player_with_a_line_a_light_gun_left_is_unplugged() {
    for emulator in [PCSX2, DUCKSTATION] {
        let fixture = emulator.with(&emulator.layout());
        run(&fixture, &pads_of(2), Flags::default());
        let text = fixture.home.read(emulator.config);
        let left = text.replacen("[Pad2]\n", "[Pad2]\nTrigger = Pointer-0/LeftButton\n", 1);
        assert_ne!(left, text);
        std::fs::write(fixture.home.path().join(emulator.config), &left).expect("write");

        run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(emulator.kind_of(&fixture, emulator.config, 2), "None");
    }
}

#[test]
fn a_type_the_intent_sets_is_left_to_it_in_the_config_and_in_a_games_profile() {
    for (emulator, file) in [(PCSX2, "PCSX2.ini"), (DUCKSTATION, "settings.ini")] {
        for kind in [emulator.kind, "None"] {
            let fixture = emulator.with(&format!(
                "{}[layout.{}.game.{}]\ncross = \"east\"\ncircle = \"south\"\n",
                emulator.layout(),
                emulator.system,
                emulator.game
            ));
            // The profile holds what the layout wrote before the entry was there.
            run(&fixture, &pads_of(2), Flags::default());
            run(&fixture, &pads_of(1), Flags::default());
            fixture.intent_file(
                &format!("emulators/{}.toml", emulator.name),
                &format!("[\"{file}\".Pad2]\nType = \"{kind}\"\n"),
            );

            for count in [1, 2, 1] {
                let report = run(&fixture, &pads_of(count), Flags::default());

                assert_eq!(emulator.kind_of(&fixture, emulator.config, 2), kind);
                assert_eq!(emulator.kind_of(&fixture, emulator.profile, 2), kind);
                assert!(
                    unplugged(&report.targets[0].changes).is_empty(),
                    "{report:?}"
                );
                let again = run(&fixture, &pads_of(count), Flags::default());
                assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
            }
        }
    }
}
