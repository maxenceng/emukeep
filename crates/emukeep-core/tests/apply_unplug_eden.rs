//! `apply` on Eden's fixture home after a pad has gone: the player it served is unplugged.

mod support;

use emukeep_core::apply::{Change, Status, json, text};
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/eden/qt-config.ini";

fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some(
            (0..count)
                .map(|order| {
                    let mut pad = ds4(order);
                    pad.guid = emukeep_core::controllers::SdlGuid::parse(
                        "05008fe54c050000cc09000000006800",
                    )
                    .expect("a GUID");
                    pad
                })
                .collect(),
        ),
        docked: true,
    }
}

fn eden(intent: &str) -> Fixture {
    let fixture = machine("eden-native", "eden", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

fn has(fixture: &Fixture, line: &str) -> bool {
    fixture.home.read(CONFIG).lines().any(|found| found == line)
}

#[test]
fn a_player_whose_pad_has_gone_is_unplugged_and_plugged_in_again_when_it_is_back() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    assert!(has(&fixture, "player_1_connected=true"));

    run(&fixture, &pads_of(1), Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(has(&fixture, "player_1_connected=false"), "{text}");
    assert!(has(&fixture, "player_0_connected=true"), "{text}");

    run(&fixture, &pads_of(2), Flags::default());

    assert!(has(&fixture, "player_1_connected=true"));
}

const KEYBOARD: &str = "\"code:65,engine:keyboard,toggle:0\"";

/// Gives `key` of the config the value `value`, as one the user set.
fn set_key(fixture: &Fixture, key: &str, value: &str) {
    let path = fixture.home.path().join(CONFIG);
    let text = std::fs::read_to_string(&path).expect("read the config");
    let text: String = text
        .lines()
        .filter(|line| {
            !line.starts_with(&format!("{key}=")) && !line.starts_with(&format!("{key}\\default="))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    let added = format!("[Controls]\n{key}\\default=false\n{key}={value}\n");
    std::fs::write(&path, text.replacen("[Controls]\n", &added, 1)).expect("write the config");
}

#[test]
fn a_player_with_a_layout_button_of_their_own_on_the_keyboard_is_left_byte_for_byte() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    set_key(&fixture, "player_1_button_a", KEYBOARD);
    let before = fixture.home.read(CONFIG);

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_keyboard_player_is_left_byte_for_byte() {
    let fixture = eden("[layout.switch]\n");
    set_key(&fixture, "player_1_connected", "true");
    set_key(&fixture, "player_1_button_a", KEYBOARD);

    run(&fixture, &pads_of(1), Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(has(&fixture, "player_1_connected=true"), "{text}");
    assert!(
        has(&fixture, &format!("player_1_button_a={KEYBOARD}")),
        "{text}"
    );
}

#[test]
fn a_key_at_edens_keyboard_default_does_not_make_a_pad_player_mixed() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let path = fixture.home.path().join(CONFIG);
    let text = fixture.home.read(CONFIG).replacen(
        "[Controls]\n",
        &format!(
            "[Controls]\nplayer_1_button_slleft\\default=true\nplayer_1_button_slleft={KEYBOARD}\n"
        ),
        1,
    );
    std::fs::write(path, text).expect("write the config");

    run(&fixture, &pads_of(1), Flags::default());

    assert!(has(&fixture, "player_1_connected=false"));
}

#[test]
fn the_last_of_four_players_is_unplugged_and_the_fifth_is_never_touched() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(4), Flags::default());
    set_key(&fixture, "player_4_connected", "true");
    set_key(
        &fixture,
        "player_4_button_a",
        "\"engine:sdl,port:4,button:1\"",
    );

    run(&fixture, &pads_of(3), Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(has(&fixture, "player_3_connected=false"), "{text}");
    assert!(has(&fixture, "player_2_connected=true"), "{text}");
    assert!(has(&fixture, "player_4_connected=true"), "{text}");
}

#[test]
fn with_no_pad_and_with_pads_that_could_not_be_listed_no_player_is_unplugged() {
    for none in [Some(Vec::new()), None] {
        let fixture = eden("[layout.switch]\n");
        run(&fixture, &pads_of(2), Flags::default());
        let before = fixture.home.read(CONFIG);
        let none = Pads {
            pads: none,
            docked: true,
        };

        run(&fixture, &none, Flags::default());

        assert_eq!(fixture.home.read(CONFIG), before);
    }
}

#[test]
fn an_intent_without_layouts_or_with_hotkeys_alone_keeps_the_players() {
    for intent in ["", "[hotkeys]\n"] {
        let fixture = eden("[layout.switch]\n");
        run(&fixture, &pads_of(2), Flags::default());
        fixture.intent_file("emukeep.toml", intent);

        run(&fixture, &pads_of(1), Flags::default());

        assert!(has(&fixture, "player_1_connected=true"), "{intent}");
    }
}

#[test]
fn a_second_run_with_the_same_pads_writes_nothing() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    run(&fixture, &pads_of(1), Flags::default());
    let before = fixture.home.read(CONFIG);

    let again = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_dry_run_names_the_player_it_would_unplug_and_a_run_the_one_it_did() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let unplugged = Change::Unplugged {
        player: 2,
        system: "switch".to_owned(),
        game: None,
    };
    let dry = Flags {
        dry_run: true,
        force: false,
    };

    let planned = run(&fixture, &pads_of(1), dry);

    assert!(
        planned.targets[0].changes.contains(&unplugged),
        "{planned:?}"
    );
    assert!(
        has(&fixture, "player_1_connected=true"),
        "nothing is written"
    );
    assert!(
        text(&planned).contains("would unplug player 2 (switch)\n"),
        "{}",
        text(&planned)
    );

    let done = run(&fixture, &pads_of(1), Flags::default());

    assert!(done.targets[0].changes.contains(&unplugged), "{done:?}");
    assert!(
        text(&done).contains("unplugged player 2 (switch)\n"),
        "{}",
        text(&done)
    );
    assert!(
        json(&done).contains(r#"{"kind":"unplugged","player":2,"system":"switch","game":null}"#),
        "{}",
        json(&done)
    );
}

const GAME: &str = ".config/eden/custom/01007300020FA000.ini";
const GAME_LAYOUT: &str = "[layout.switch]\n[layout.switch.game.01007300020FA000]\na = \"south\"\n";

#[test]
fn a_player_a_game_of_its_own_layout_plugs_in_is_unplugged_there_too() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(2), Flags::default());
    let path = fixture.home.path().join(GAME);
    let connected = "player_1_connected\\default=false\nplayer_1_connected=true\n";
    let text =
        fixture
            .home
            .read(GAME)
            .replacen("[Controls]\n", &format!("[Controls]\n{connected}"), 1);
    std::fs::write(path, text).expect("write the game file");

    let report = run(&fixture, &pads_of(1), Flags::default());

    let game = fixture.home.read(GAME);
    assert!(game.contains("player_1_connected=false\n"), "{game}");
    assert!(
        report.targets[0].changes.contains(&Change::Unplugged {
            player: 2,
            system: "switch".to_owned(),
            game: Some("01007300020FA000".to_owned()),
        }),
        "{report:?}"
    );
    let again = run(&fixture, &pads_of(1), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}
