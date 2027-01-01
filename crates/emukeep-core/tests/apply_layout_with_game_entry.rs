//! The first `apply` of a game's layout together with a native entry for the same game. The run
//! saves a new input profile, which the install it is read back through did not have.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine};
use support::layouts::{Pads, ds4, run};

fn eden_pad(port: usize) -> emukeep_core::controllers::ConnectedPad {
    let mut pad = ds4(port);
    pad.guid = emukeep_core::controllers::SdlGuid::parse("05008fe54c050000cc09000000006800")
        .expect("a GUID");
    pad
}

#[track_caller]
fn succeeds(home: &str, name: &str, layout: &str, entries: &str) {
    let fixture = machine(home, name, entries);
    fixture.intent_file("emukeep.toml", layout);
    let pad = if name == "eden" { eden_pad(0) } else { ds4(0) };
    let pads = Pads {
        pads: Some(vec![pad]),
        docked: true,
    };

    let report = run(&fixture, &pads, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
}

#[test]
fn eden() {
    succeeds(
        "eden-native",
        "eden",
        "[layout.switch]\n[layout.switch.game.01007300020FA000]\na = \"south\"\n",
        "[game.01007300020FA000.\"custom.ini\".Controls]\nplayer_1_connected = false\n",
    );
}

#[test]
fn pcsx2() {
    succeeds(
        "pcsx2-native",
        "pcsx2",
        "[layout.ps2]\n[layout.ps2.game.SLUS-21269_28703748]\ncross = \"east\"\n",
        "[game.SLUS-21269_28703748.\"GameSettings.ini\".\"EmuCore/GS\"]\nupscale_multiplier = 4\n",
    );
}

#[test]
fn duckstation() {
    succeeds(
        "duckstation-native",
        "duckstation",
        "[layout.ps1]\n[layout.ps1.game.SLUS-00594]\ncross = \"east\"\n",
        "[game.SLUS-00594.\"GameSettings.ini\".GPU]\nResolutionScale = 4\n",
    );
}

#[test]
fn cemu() {
    succeeds(
        "cemu-native",
        "cemu",
        "[layout.wiiu]\n[layout.wiiu.game.00050000101c9500]\na = \"south\"\n",
        "[game.00050000101c9500.\"gameProfile.ini\".CPU]\nthreadQuantum = 45000\n",
    );
}

#[test]
fn dolphin() {
    succeeds(
        "dolphin-native",
        "dolphin",
        "[layout.gamecube]\n[layout.gamecube.game.GALE01]\na = \"east\"\n",
        "[game.GALE01.\"GameSettings.ini\".Video_Settings]\nMSAA = 2\n",
    );
}

/// The blocks of the example under the heading, as `(file, text)`.
fn example(heading: &str) -> Vec<(&'static str, String)> {
    let page = include_str!("../../../docs/layouts.md");
    let (_, section) = page.split_once(heading).expect("the heading");
    let section = section.split("\n##").next().unwrap_or_default();
    section
        .split("```toml\n# ")
        .skip(1)
        .map(|block| {
            let (block, _) = block.split_once("```").expect("a closed block");
            let (file, text) = block.split_once('\n').expect("a file name");
            (file, text.to_owned())
        })
        .collect()
}

#[test]
fn a_games_own_entry_wins_as_the_example_of_the_layouts_page_says() {
    let blocks = example("### A game's own entry wins");
    let [("emukeep.toml", layout), ("emulators/eden.toml", entries)] = &blocks[..] else {
        panic!("not the two files expected: {blocks:?}");
    };
    let pads = Pads {
        pads: Some(vec![eden_pad(0), eden_pad(1)]),
        docked: true,
    };
    // Without the entry the layout plugs player 2 in, so the value is the entry's doing.
    for (entries, connected) in [("", "true"), (entries.as_str(), "false")] {
        let fixture = machine("eden-native", "eden", entries);
        fixture.intent_file("emukeep.toml", layout);

        let report = run(&fixture, &pads, Flags::default());

        assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
        let game = fs::read_to_string(
            fixture
                .home
                .path()
                .join(".config/eden/custom/01007300020FA000.ini"),
        )
        .expect("the game's file");
        let line = format!("player_1_connected={connected}");
        assert!(game.lines().any(|found| found == line), "{line}:\n{game}");
    }
}
