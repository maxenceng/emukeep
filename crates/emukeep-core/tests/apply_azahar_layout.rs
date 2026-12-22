//! `apply` of layouts on Azahar's fixture home, with a DualShock 4 connected.

mod support;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::doctor::Fixture;
use support::layouts::{Pads, ds4, run};

const CONFIG: &str = ".config/azahar-emu/qt-config.ini";
const GUID: &str = "03008fe54c050000cc09000000006800";

fn pads() -> Pads {
    Pads {
        pads: Some(vec![ds4(0)]),
        docked: false,
    }
}

fn azahar(intent: &str) -> Fixture {
    let fixture = machine("azahar-native", "azahar", "");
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
fn the_default_layout_writes_the_bindings_the_dualshock_script_writes() {
    let fixture = azahar("[layout.3ds]\n");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    let device = format!("engine:sdl,guid:{GUID},port:0");
    let at = |key: &str| line(&text, &format!("profiles\\1\\{key}"));
    // Nintendo positions: A is the east button (1), B the south one (0).
    assert_eq!(at("button_a"), format!("\"button:1,{device}\""));
    assert_eq!(at("button_b"), format!("\"button:0,{device}\""));
    assert_eq!(at("button_x"), format!("\"button:3,{device}\""));
    assert_eq!(at("button_y"), format!("\"button:2,{device}\""));
    // The d-pad is buttons 11 to 14 with this SDL build.
    assert_eq!(at("button_up"), format!("\"button:11,{device}\""));
    assert_eq!(at("button_right"), format!("\"button:14,{device}\""));
    assert_eq!(at("button_start"), format!("\"button:6,{device}\""));
    assert_eq!(at("button_select"), format!("\"button:4,{device}\""));
    assert_eq!(at("button_home"), format!("\"button:5,{device}\""));
    assert_eq!(
        at("button_zl"),
        format!("\"axis:4,direction:+,{device},threshold:0.5\"")
    );
    assert_eq!(
        at("circle_pad"),
        format!("\"axis_x:0,axis_y:1,deadzone:0.100000,{device}\"")
    );
    assert_eq!(
        at("c_stick"),
        format!("\"axis_x:2,axis_y:3,deadzone:0.100000,{device}\"")
    );
    let again = run(&fixture, &pads(), Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_layout_warns_that_azahar_has_no_per_game_input_and_the_global_one_is_written() {
    let fixture = azahar("[layout.3ds]\n[layout.3ds.game.0004000000033500]\na = \"south\"\n");
    let game = ".config/azahar-emu/custom/0004000000033500.ini";
    let before = fixture.home.read(game);

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("no per-game input")),
        "{report:?}"
    );
    assert_eq!(fixture.home.read(game), before);
}

#[test]
fn with_no_pad_the_layout_is_skipped_with_a_warning_naming_the_target() {
    let fixture = azahar("[layout.3ds]\n");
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
            .any(|w| w.contains("azahar")),
        "{report:?}"
    );
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_motion_source_sets_the_profiles_motion_device_and_none_named_leaves_it() {
    let fixture = azahar("[layout.3ds]\n");
    run(&fixture, &pads(), Flags::default());
    assert!(
        !fixture.home.read(CONFIG).contains("motion_device"),
        "the 3DS keeps its motion when the layout names no source"
    );

    fixture.intent_file("emukeep.toml", "[layout.3ds]\nmotion = \"pad\"\n");
    run(&fixture, &pads(), Flags::default());
    let text = fixture.home.read(CONFIG);
    assert_eq!(
        line(&text, "profiles\\1\\motion_device"),
        format!("\"engine:sdl,guid:{GUID},port:0\"")
    );

    fixture.intent_file("emukeep.toml", "[layout.3ds]\nmotion = \"dsu\"\n");
    run(&fixture, &pads(), Flags::default());
    let text = fixture.home.read(CONFIG);
    assert_eq!(
        line(&text, "profiles\\1\\motion_device"),
        "\"engine:cemuhookudp\""
    );
}

#[test]
fn the_mouse_stays_the_touchscreen_when_the_keyboard_bindings_go() {
    let fixture = azahar("[layout.3ds]\n");
    let path = fixture.home.path().join(CONFIG);
    let text = std::fs::read_to_string(&path).expect("the config");
    let touch = "profiles\\1\\touch_device=engine:emu_window\n";
    std::fs::write(
        &path,
        text.replacen("[Controls]\n", &format!("[Controls]\n{touch}"), 1),
    )
    .expect("write the touch device");

    let report = run(&fixture, &pads(), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        fixture.home.read(CONFIG).contains(touch),
        "the mouse is the touchscreen"
    );
}
