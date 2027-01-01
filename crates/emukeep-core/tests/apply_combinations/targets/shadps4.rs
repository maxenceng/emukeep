use std::path::Path;

use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, put};

const EMU: &str = "emulators/shadps4.toml";
const MAIN: &str = "emukeep.toml";

/// The config the patches home lacks and an install, which no fixture home holds.
fn setup(home: &Path) {
    put(
        home,
        ".local/share/shadPS4/config.json",
        "{\n  \"GPU\": {\n    \"full_screen\": true,\n    \"hdr_allowed\": false,\n    \"internal_screen_height\": 720\n  }\n}\n",
    );
    // The index a shipped patch file is listed in, which the fixture folder lacks.
    put(
        home,
        ".local/share/shadPS4/patches/shadPS4/files.json",
        "{\"Bloodborne.xml\": [\"CUSA00207\", \"CUSA03173\"]}\n",
    );
    put(home, "Applications/Shadps4-qt.AppImage", "");
}

pub fn target() -> Target {
    let config = ".local/share/shadPS4/config.json";
    let patches = ".local/share/shadPS4/patches";
    Target {
        name: "shadps4",
        home: "shadps4-patches",
        setup,
        base: vec![line(
            EMU,
            "paths",
            "\"config.json\" = { path = \"~/.local/share/shadPS4/config.json\", format = \"json\" }",
        )],
        files: vec![
            (
                "Mine/Mine.xml",
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Patch>\n    <TitleID>\n        <ID>CUSA99999</ID>\n    </TitleID>\n</Patch>\n",
            ),
            (
                "Game/Game.xml",
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Patch>\n    <TitleID>\n        <ID>CUSA00207</ID>\n    </TitleID>\n</Patch>\n",
            ),
        ],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"config.json\".GPU", &["full_screen = false"])
                .owns(config, &["/GPU/full_screen"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"config.json\".GPU",
                    &["hdr_allowed = { unset = true }"],
                )
                .owns(config, &["/GPU/hdr_allowed"]),
            Kind::new("display", &[Tag::Display])
                .with(MAIN, "profile.default", &[])
                .with(
                    MAIN,
                    "profile.default.shadps4.\"config.json\".GPU",
                    &["internal_screen_height = 1080"],
                )
                .owns(config, &["/GPU/internal_screen_height"]),
            Kind::new("place", &[Tag::Place])
                .with(EMU, "", &["place = [\"Mine/Mine.xml\"]"])
                .owns(&format!("{patches}/Mine/*"), &["*"]),
            Kind::new("game place", &[Tag::GamePlace])
                .with(EMU, "game.CUSA00207", &["place = [\"Game/Game.xml\"]"])
                .owns(&format!("{patches}/Game/*"), &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(EMU, "game.CUSA00207", &["enable = [\"50% Text scale\"]"])
                .owns(&format!("{patches}/shadPS4/*"), &["*"]),
        ],
        expected: vec![
            expected(&["global native"], config, "/GPU/full_screen", "false"),
            gone(&["unset"], config, "/GPU/hdr_allowed"),
            expected(&["display"], config, "/GPU/internal_screen_height", "1080"),
            expected(
                &["place"],
                &format!("{patches}/Mine/files.json"),
                "/Mine.xml/0",
                "\"CUSA99999\"",
            ),
            expected(
                &["game place"],
                &format!("{patches}/Game/files.json"),
                "/Game.xml/0",
                "\"CUSA00207\"",
            ),
            expected(
                &["enable"],
                &format!("{patches}/shadPS4/Bloodborne.xml"),
                "/Patch[0]/Metadata[2]/@Name",
                "50% Text scale",
            ),
            expected(
                &["enable"],
                &format!("{patches}/shadPS4/Bloodborne.xml"),
                "/Patch[0]/Metadata[2]/@isEnabled",
                "true",
            ),
            expected(
                &["enable"],
                &format!("{patches}/shadPS4/Bloodborne.xml"),
                "/Patch[0]/Metadata[0]/@isEnabled",
                "false",
            ),
        ],
        refusals: vec![Refusal::new(
            "a key set globally and in a profile",
            &["display"],
            "may not also be set globally",
            vec![line(
                EMU,
                "\"config.json\".GPU",
                "internal_screen_height = 2160",
            )],
        )],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
