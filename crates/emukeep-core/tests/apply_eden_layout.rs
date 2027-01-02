mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/eden/qt-config.ini";
const GUID: &str = "050000004c050000cc09000000006800";

fn eden_ds4(order: usize) -> emukeep_core::controllers::ConnectedPad {
    let mut pad = ds4(order);
    pad.guid = emukeep_core::controllers::SdlGuid::parse("05008fe54c050000cc09000000006800")
        .expect("a GUID");
    pad
}

fn pads() -> Pads {
    Pads {
        pads: Some(vec![eden_ds4(0)]),
        docked: true,
    }
}

fn eden(intent: &str) -> Fixture {
    let fixture = machine("eden-native", "eden", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

fn line(text: &str, key: &str) -> String {
    text.lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("no {key} in\n{text}"))
        .to_owned()
}

#[test]
fn the_default_layout_writes_the_bindings_the_dualshock_script_writes_with_the_pads_own_numbers() {
    let fixture = eden("[layout.switch]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    let device = format!("engine:sdl,port:0,guid:{GUID}");
    assert_eq!(
        line(&text, "player_0_button_a"),
        format!("\"{device},button:1\"")
    );
    assert_eq!(
        line(&text, "player_0_button_b"),
        format!("\"{device},button:0\"")
    );
    assert_eq!(
        line(&text, "player_0_button_x"),
        format!("\"{device},button:3\"")
    );
    assert_eq!(
        line(&text, "player_0_button_y"),
        format!("\"{device},button:2\"")
    );
    assert_eq!(
        line(&text, "player_0_button_l"),
        format!("\"{device},button:9\"")
    );
    assert_eq!(
        line(&text, "player_0_button_zl"),
        format!("\"engine:sdl,invert:+,port:0,guid:{GUID},axis:4,threshold:0.500000\"")
    );
    assert_eq!(
        line(&text, "player_0_button_dup"),
        format!("\"{device},direction:up,hat:0\"")
    );
    assert_eq!(
        line(&text, "player_0_button_minus"),
        format!("\"{device},button:4\"")
    );
    assert_eq!(
        line(&text, "player_0_button_plus"),
        format!("\"{device},button:6\"")
    );
    assert_eq!(
        line(&text, "player_0_button_home"),
        format!("\"{device},button:5\"")
    );
    assert_eq!(
        line(&text, "player_0_lstick"),
        format!(
            "\"{device},axis_x:0,offset_x:-0.000000,axis_y:1,offset_y:0.000000,invert_x:+,invert_y:+,deadzone:0.150000\""
        )
    );
    assert_eq!(
        line(&text, "player_0_motionleft"),
        format!("\"{device},motion:0\"")
    );
    assert_eq!(line(&text, "mouse_panning"), "false");
    assert_eq!(line(&text, "player_0_type"), "0");
    assert!(text.contains("player_0_button_a\\default=false"), "{text}");
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn the_quit_hotkey_is_the_switch_buttons_the_layout_makes_of_its_elements() {
    let fixture = eden("[layout.switch]\n[hotkeys]\n");

    run(&fixture, &pads(), Flags::default());

    let text = fixture.home.read(CONFIG);
    assert_eq!(
        line(
            &text,
            "Shortcuts\\Main%20Window\\Exit%20Eden\\Controller_KeySeq"
        ),
        "Minus+Plus"
    );
}

#[test]
fn a_pad_sdl_has_no_mapping_for_is_refused() {
    let fixture = eden("[layout.switch]\n");
    let mut pad = eden_ds4(0);
    pad.details.mapping = None;
    let unmapped = Pads {
        pads: Some(vec![pad]),
        docked: true,
    };
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &unmapped, Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.clone().unwrap_or_default();
    assert!(reason.contains("no mapping"), "{reason}");
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn undocked_with_the_decks_own_pad_as_player_one_the_type_is_handheld() {
    let fixture = eden("[layout.switch]\n");
    let mut deck = eden_ds4(0);
    deck.vendor = 0x28de;
    deck.product = 0x1205;
    let undocked = Pads {
        pads: Some(vec![deck]),
        docked: false,
    };

    run(&fixture, &undocked, Flags::default());

    assert_eq!(line(&fixture.home.read(CONFIG), "player_0_type"), "4");
}

#[test]
fn a_game_layout_is_an_input_profile_the_games_file_selects() {
    let fixture = eden("[layout.switch]\n[layout.switch.game.01007300020FA000]\na = \"south\"\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let game = fixture
        .home
        .read(".config/eden/custom/01007300020FA000.ini");
    assert!(
        game.contains("player_0_profile_name=emukeep-switch-01007300020FA000"),
        "{game}"
    );
    assert!(game.contains("resolution_setup=6"), "the rest stays");
    let profile = fixture
        .home
        .read(".config/eden/input/emukeep-switch-01007300020FA000.ini");
    assert!(
        profile.contains(&format!(
            "button_a=\"engine:sdl,port:0,guid:{GUID},button:0\""
        )),
        "{profile}"
    );
}

#[test]
fn with_no_pad_the_layout_is_skipped_with_a_warning_naming_the_target() {
    let fixture = eden("[layout.switch]\n");
    let before = fixture.home.read(CONFIG);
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
            .any(|w| w.contains("eden")),
        "{report:?}"
    );
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_dsu_motion_reads_emudecks_gyro_server_and_off_removes_the_motion_keys() {
    let fixture = eden("[layout.switch]\nmotion = \"dsu\"\n");

    run(&fixture, &pads(), Flags::default());

    let text = fixture.home.read(CONFIG);
    let dsu =
        "\"engine:cemuhookudp,guid:0000000000000000000000007f000001,port:26760,pad:0,motion:0\"";
    assert_eq!(line(&text, "player_0_motionleft"), dsu);
    assert_eq!(line(&text, "player_0_motionright"), dsu);
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");

    fixture.intent_file("emukeep.toml", "[layout.switch]\nmotion = \"off\"\n");
    run(&fixture, &pads(), Flags::default());
    let text = fixture.home.read(CONFIG);
    assert!(
        !text.lines().any(|l| l.starts_with("player_0_motionleft")),
        "{text}"
    );
    assert!(
        !text.lines().any(|l| l.starts_with("player_0_motionright")),
        "{text}"
    );
    assert!(text.contains("player_0_button_a="), "{text}");
}

#[test]
fn a_game_layout_is_written_to_the_games_own_file_where_eden_reads_it() {
    let fixture = eden("[layout.switch]\n[layout.switch.game.01007300020FA000]\na = \"south\"\n");
    let two = Pads {
        pads: Some(vec![eden_ds4(0), eden_ds4(1)]),
        docked: true,
    };

    run(&fixture, &two, Flags::default());

    let game = fixture
        .home
        .read(".config/eden/custom/01007300020FA000.ini");
    for (player, port) in [(0, 0), (1, 1)] {
        assert_eq!(
            line(&game, &format!("player_{player}_button_a")),
            format!("\"engine:sdl,port:{port},guid:{GUID},button:0\"")
        );
    }
}
