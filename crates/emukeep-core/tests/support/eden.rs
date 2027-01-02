use emukeep_core::controllers::{ConnectedPad, SdlGuid};

use super::apply::machine;
use super::doctor::Fixture;
use super::layouts::{Pads, ds4};

pub const ID: &str = "01007300020FA000";
pub const CONFIG: &str = ".config/eden/qt-config.ini";
pub const GAME: &str = ".config/eden/custom/01007300020FA000.ini";
pub const PROFILE: &str = ".config/eden/input/emukeep-switch-01007300020FA000.ini";
pub const GUID: &str = "050000004c050000cc09000000006800";
pub const GAME_LAYOUT: &str =
    "[layout.switch]\n[layout.switch.game.01007300020FA000]\na = \"south\"\n";

pub fn pad(order: usize) -> ConnectedPad {
    let mut pad = ds4(order);
    pad.guid = SdlGuid::parse("05008fe54c050000cc09000000006800").expect("a GUID");
    pad
}

pub fn pads_of(count: usize) -> Pads {
    Pads {
        pads: Some((0..count).map(pad).collect()),
        docked: true,
    }
}

pub fn eden(intent: &str) -> Fixture {
    let fixture = machine("eden-native", "eden", "");
    fixture.intent_file("emukeep.toml", intent);
    fixture
}

pub fn write(fixture: &Fixture, relative: &str, text: &str) {
    let path = fixture.home.path().join(relative);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create the folder");
    std::fs::write(path, text).expect("write the file");
}

pub fn lines_of(text: &str, prefix: &str) -> Vec<String> {
    text.lines()
        .filter(|line| line.starts_with(prefix))
        .map(str::to_owned)
        .collect()
}

#[track_caller]
pub fn has(text: &str, line: &str) {
    assert!(
        text.lines().any(|found| found == line),
        "no `{line}` in\n{text}"
    );
}

pub fn as_eden_saves(text: &str) -> String {
    let mut saved = String::new();
    for line in text.lines() {
        let defaulted = ["_type", "player_0_connected", "_vibration_enabled"]
            .iter()
            .any(|name| line.contains(name));
        let line = match line.split_once("\\default=") {
            Some((key, _)) if defaulted => format!("{key}\\default=true"),
            _ => line.to_owned(),
        };
        saved.push_str(&line);
        saved.push('\n');
        if line.starts_with("player_0_button_a=") || line.starts_with("player_1_button_a=") {
            let player = &line[..8];
            for extra in ["button_slleft", "button_screenshot"] {
                saved.push_str(&format!(
                    "{player}_{extra}\\default=false\n{player}_{extra}=\"engine:keyboard,code:81,toggle:0\"\n"
                ));
            }
            saved.push_str(&format!(
                "{player}_body_color_left\\default=true\n{player}_body_color_left=702950\n"
            ));
        }
    }
    saved
}
