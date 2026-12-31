//! `apply` on Ryubing's fixture home after a pad has gone: an unplugged player has no item in
//! `input_config`, as Ryubing gives a keyboard to an item whose pad is not there.

mod support;

use emukeep_core::adapters::{Adapter, Host, RyubingAdapter};
use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/Ryujinx/Config.json";

fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some((0..count).map(ds4).collect()),
        docked: true,
    }
}

fn ryubing(intent: &str) -> Fixture {
    let fixture = machine("ryubing-native", "ryubing", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

/// The players that have an item in `input_config` of `file`, in order.
fn items(fixture: &Fixture, file: &str) -> Vec<String> {
    let text = fixture.home.read(file);
    let from = text.find("\"input_config\"").expect("an input list");
    let to = text[from..]
        .find("\"rainbow_speed\"")
        .expect("the key after the list");
    text[from..from + to]
        .match_indices("\"player_index\": \"")
        .map(|(at, found)| {
            let rest = &text[from + at + found.len()..];
            rest[..rest.find('"').expect("a closing quote")].to_owned()
        })
        .collect()
}

#[test]
fn a_player_whose_pad_has_gone_loses_their_item_and_gets_one_again_with_the_pad() {
    let fixture = ryubing("[layout.switch]\n");
    run(&fixture, &pads_of(3), Flags::default());
    assert_eq!(items(&fixture, CONFIG), ["Player1", "Player2", "Player3"]);

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(items(&fixture, CONFIG), ["Player1"]);

    run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(items(&fixture, CONFIG), ["Player1", "Player2"]);
}

fn change(fixture: &Fixture, file: &str, from: &str, to: &str) {
    let text = fixture.home.read(file);
    let at = text
        .rfind("\"player_index\": \"Player2\"")
        .expect("player 2");
    let start = text[..at].rfind("\n    {").expect("the item of player 2");
    let item = &text[start..at];
    assert!(item.contains(from), "{from:?} is not in\n{item}");
    let changed = format!(
        "{}{}{}",
        &text[..start],
        item.replacen(from, to, 1),
        &text[at..]
    );
    std::fs::write(fixture.home.path().join(file), changed).expect("write the config");
}

#[test]
fn a_keyboard_item_and_one_ryubing_swaps_by_itself_are_left_byte_for_byte() {
    for (from, to) in [
        ("\"GamepadSDL3\"", "\"WindowKeyboard\""),
        (
            "\"version\": 1",
            "\"version\": 1, \"enable_dynamic_gamepad_swap\": true",
        ),
    ] {
        let fixture = ryubing("[layout.switch]\n");
        run(&fixture, &pads_of(2), Flags::default());
        change(&fixture, CONFIG, from, to);
        let before = fixture.home.read(CONFIG);

        run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(fixture.home.read(CONFIG), before, "{to}");
    }
}

#[test]
fn a_player_whose_assignment_swaps_devices_keeps_their_item() {
    for (swaps, players) in [(true, 2), (false, 1)] {
        let fixture = ryubing("[layout.switch]\n");
        run(&fixture, &pads_of(2), Flags::default());
        let assignments = format!(
            "\"player_input_assignments\": [{{\"player_index\": \"Player2\", \"enable_dynamic_input_swap\": {swaps}, \"devices\": []}}],\n  \"input_config\""
        );
        let text = fixture
            .home
            .read(CONFIG)
            .replacen("\"input_config\"", &assignments, 1);
        std::fs::write(fixture.home.path().join(CONFIG), text).expect("write the config");

        run(&fixture, &pads_of(1), Flags::default());

        assert_eq!(items(&fixture, CONFIG).len(), players, "{swaps}");
    }
}

#[test]
fn with_no_pad_and_with_a_system_not_named_no_item_is_removed() {
    let fixture = ryubing("[layout.switch]\n");
    run(&fixture, &pads_of(4), Flags::default());
    let before = fixture.home.read(CONFIG);
    for none in [Some(Vec::new()), None] {
        let none = Pads {
            pads: none,
            docked: true,
        };
        run(&fixture, &none, Flags::default());
        assert_eq!(fixture.home.read(CONFIG), before);
    }
    for intent in ["[hotkeys]\n", ""] {
        fixture.intent_file("emukeep.toml", intent);
        run(&fixture, &pads_of(1), Flags::default());
        assert_eq!(fixture.home.read(CONFIG), before, "{intent}");
    }
}

#[test]
fn a_report_names_the_players_and_a_second_run_writes_nothing() {
    let fixture = ryubing("[layout.switch]\n");
    run(&fixture, &pads_of(4), Flags::default());
    let dry = Flags {
        dry_run: true,
        force: false,
    };
    let before = fixture.home.read(CONFIG);

    let planned = run(&fixture, &pads_of(3), dry);
    assert_eq!(fixture.home.read(CONFIG), before);
    let done = run(&fixture, &pads_of(3), Flags::default());
    let again = run(&fixture, &pads_of(3), Flags::default());

    let fourth = Change::Unplugged {
        player: 4,
        system: "switch".to_owned(),
        game: None,
    };
    for report in [&planned, &done] {
        assert!(report.targets[0].changes.contains(&fourth), "{report:?}");
    }
    assert_eq!(items(&fixture, CONFIG), ["Player1", "Player2", "Player3"]);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_games_own_input_list_loses_the_player_too() {
    let fixture =
        ryubing("[layout.switch]\n[layout.switch.game.01007300020fa000]\na = \"south\"\n");
    let game = ".config/Ryujinx/games/01007300020fa000/Config.json";
    run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(items(&fixture, game), ["Player1", "Player2"]);

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(items(&fixture, game), ["Player1"]);
    assert!(
        report.targets[0].changes.contains(&Change::Unplugged {
            player: 2,
            system: "switch".to_owned(),
            game: Some("01007300020fa000".to_owned()),
        }),
        "{report:?}"
    );
    run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(items(&fixture, game), ["Player1", "Player2"]);
}

#[test]
fn what_is_assigned_to_a_player_with_no_item_is_marked_as_unplugged() {
    let fixture = ryubing("[layout.switch]\n");
    let assigned = |player: &str, pad: usize| {
        format!(
            "{{\"player_index\": \"{player}\", \"enable_dynamic_input_swap\": false, \"devices\": [{{\"type\": \"Controller\", \"id\": \"{pad}-00000003-054c-0000-cc09-000000006800\"}}]}}"
        )
    };
    let list = format!(
        "\"player_input_assignments\": [{}, {}],\n  \"input_config\"",
        assigned("Player1", 0),
        assigned("Player2", 1)
    );
    let text = fixture
        .home
        .read(CONFIG)
        .replacen("\"input_config\"", &list, 1);
    std::fs::write(fixture.home.path().join(CONFIG), text).expect("write the config");
    run(&fixture, &pads_of(2), Flags::default());

    run(&fixture, &pads_of(1), Flags::default());

    let adapter = RyubingAdapter::new(
        "ryubing",
        Host {
            path: vec![fixture.home.path().join("usr/bin")],
            flatpak_system: None,
            ..Host::at(fixture.home.path())
        },
    );
    let install = adapter.installs().remove(0);
    let found: Vec<(String, bool)> = adapter
        .bindings(&install)
        .expect("bindings")
        .found
        .into_iter()
        .filter(|binding| binding.place.starts_with("player_input_assignments"))
        .filter(|binding| binding.file == fixture.home.path().join(CONFIG))
        .map(|binding| (binding.place, binding.unplugged))
        .collect();
    assert_eq!(
        found,
        [
            ("player_input_assignments[0].devices[0]".to_owned(), false),
            ("player_input_assignments[1].devices[0]".to_owned(), true),
        ]
    );
}
