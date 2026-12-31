//! `apply` on Eden's fixture home after a pad has gone: the player it served is unplugged.

mod support;

use emukeep_core::adapters::{Adapter, EdenAdapter, Host};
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
    // What Eden 0.2.1 saves for a button and a stick nobody set, `\default=false` included.
    set_key(
        &fixture,
        "player_1_button_dup",
        "\"engine:keyboard,code:16777235,toggle:0\"",
    );
    set_key(
        &fixture,
        "player_1_rstick",
        "\"engine:analog_from_button,up:engine$0keyboard$1code$073$1toggle$00,down:engine$0keyboard$1code$075$1toggle$00,left:engine$0keyboard$1code$074$1toggle$00,right:engine$0keyboard$1code$076$1toggle$00,modifier:engine$0keyboard$1code$00$1toggle$00,modifier_scale:0.500000\"",
    );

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

/// The lines of the game's file that say whether player 2 is plugged in.
fn game_plug(fixture: &Fixture) -> Vec<String> {
    let text = fixture.home.read(GAME);
    text.lines()
        .filter(|line| line.starts_with("player_1_connected="))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_player_a_game_of_its_own_layout_plugs_in_is_unplugged_there_too_and_back_with_the_pad() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(game_plug(&fixture), ["player_1_connected=true"]);

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert!(game_plug(&fixture).is_empty(), "{:?}", game_plug(&fixture));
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
    run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(game_plug(&fixture), ["player_1_connected=true"]);
    let again = run(&fixture, &pads_of(2), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_file_as_eden_saves_an_unplugged_player_is_plugged_in_once() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(2), Flags::default());
    let text: String = fixture
        .home
        .read(GAME)
        .lines()
        .filter(|line| !line.starts_with("player_1_connected"))
        .map(|line| format!("{line}\n"))
        .collect();
    let saved = "[Controls]\nplayer_1_connected\\default=true\nplayer_1_connected=false\n";
    std::fs::write(
        fixture.home.path().join(GAME),
        text.replacen("[Controls]\n", saved, 1),
    )
    .expect("write the game file");

    run(&fixture, &pads_of(2), Flags::default());

    assert_eq!(game_plug(&fixture), ["player_1_connected=true"]);
}

#[test]
fn what_the_intent_says_of_a_player_in_a_game_wins_there() {
    for wanted in ["true", "false"] {
        let fixture = eden(GAME_LAYOUT);
        run(&fixture, &pads_of(2), Flags::default());
        fixture.intent_file(
            "emulators/eden.toml",
            &format!(
                "[game.01007300020FA000.\"custom.ini\".Controls]\nplayer_1_connected = {wanted}\n"
            ),
        );

        for count in [2, 1] {
            let report = run(&fixture, &pads_of(count), Flags::default());

            assert_eq!(
                game_plug(&fixture),
                [format!("player_1_connected={wanted}")],
                "{report:?}"
            );
            assert!(
                !report.targets[0]
                    .changes
                    .iter()
                    .any(|change| matches!(change, Change::Unplugged { game: Some(_), .. })),
                "{report:?}"
            );
        }
    }
}

#[test]
fn a_keyboard_player_on_edens_own_keys_with_one_stick_on_a_pad_is_left() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    set_key(
        &fixture,
        "player_1_button_a",
        "\"engine:keyboard,code:67,toggle:0\"",
    );
    let before = fixture.home.read(CONFIG);

    run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_stick_made_of_a_pads_buttons_is_the_pads() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let of = |direction: &str, button: u8| {
        format!(
            "{direction}:engine$0sdl$1port$01$1guid$0050000004c050000cc09000000006800$1button$0{button}"
        )
    };
    let stick = [
        of("up", 11),
        of("down", 12),
        of("left", 13),
        of("right", 14),
    ]
    .join(",");
    set_key(
        &fixture,
        "player_1_lstick",
        &format!("\"engine:analog_from_button,{stick},modifier_scale:0.500000\""),
    );

    run(&fixture, &pads_of(1), Flags::default());

    assert!(has(&fixture, "player_1_connected=false"));
}

#[test]
fn an_absent_player_that_cannot_be_read_is_a_warning_and_the_others_are_written() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(3), Flags::default());
    let text = fixture.home.read(CONFIG);
    let twice = "[Controls]\nplayer_1_button_a=1\n";
    std::fs::write(
        fixture.home.path().join(CONFIG),
        text.replacen("[Controls]\n", twice, 1),
    )
    .expect("write the config");

    let report = run(&fixture, &pads_of(1), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(has(&fixture, "player_1_connected=true"));
    assert!(has(&fixture, "player_2_connected=false"));
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|warning| warning.starts_with("player 2 of eden is not unplugged: ")),
        "{report:?}"
    );
}

/// Each binding of a player in the files of `adapter`'s install: the file's name, the player from
/// 0 and whether it is read as unplugged.
fn bound(fixture: &Fixture) -> Vec<(String, usize, bool)> {
    let adapter = EdenAdapter::new(
        "eden",
        Host {
            path: vec![fixture.home.path().join("usr/bin")],
            flatpak_system: None,
            ..Host::at(fixture.home.path())
        },
    );
    let install = adapter.installs().remove(0);
    adapter
        .bindings(&install)
        .expect("bindings")
        .found
        .into_iter()
        .filter_map(|binding| {
            let file = binding.file.file_name()?.to_string_lossy().into_owned();
            Some((file, binding.slot?, binding.unplugged))
        })
        .collect()
}

#[test]
fn the_bindings_of_an_unplugged_player_are_marked_in_the_config_and_in_a_games_file() {
    let fixture = eden("[layout.switch]\n");
    run(&fixture, &pads_of(2), Flags::default());
    let pad = "\"engine:sdl,port:1,guid:050000004c050000cc09000000006800,button:1\"";
    std::fs::write(
        fixture.home.path().join(GAME),
        format!(
            "[Controls]\nplayer_1_profile_name=mine\nplayer_1_connected=false\nplayer_1_button_a={pad}\n"
        ),
    )
    .expect("write the game file");
    let before = bound(&fixture);
    assert!(
        before.contains(&("qt-config.ini".to_owned(), 1, false)),
        "{before:?}"
    );

    run(&fixture, &pads_of(1), Flags::default());

    let found = bound(&fixture);
    for expected in [
        ("qt-config.ini", 0, false),
        ("qt-config.ini", 1, true),
        ("01007300020FA000.ini", 1, true),
    ] {
        let expected = (expected.0.to_owned(), expected.1, expected.2);
        assert!(found.contains(&expected), "{expected:?} in {found:?}");
    }
}
