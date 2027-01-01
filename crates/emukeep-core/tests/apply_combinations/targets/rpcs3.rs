use std::path::Path;

use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, put};

const EMU: &str = "emulators/rpcs3.toml";
const MAIN: &str = "emukeep.toml";

/// The config the patches home lacks and an install, which no fixture home holds.
fn setup(home: &Path) {
    put(
        home,
        ".config/rpcs3/config.yml",
        "Core:\n  PPU Threads: 2\n  PPU Debug: false\nVideo:\n  Resolution Scale: 100\n  Aspect ratio: 16:9\n",
    );
    put(home, "Applications/rpcs3.AppImage", "");
}

pub fn target() -> Target {
    let config = ".config/rpcs3/config.yml";
    Target {
        name: "rpcs3",
        home: "rpcs3-patches",
        setup,
        base: vec![line(
            EMU,
            "paths",
            "\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }",
        )],
        files: vec![
            ("NPUA80706_patch.yml", "Version: 1.2\n"),
            ("BLES00335_patch.yml", "Version: 1.2\n"),
        ],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"config.yml\".Core", &["\"PPU Threads\" = 4"])
                .owns(config, &["Core/PPU Threads"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"config.yml\".Core",
                    &["\"PPU Debug\" = { unset = true }"],
                )
                .owns(config, &["Core/PPU Debug"]),
            Kind::new("display", &[Tag::Display])
                .with(MAIN, "profile.default", &[])
                .with(
                    MAIN,
                    "profile.default.rpcs3.\"config.yml\".Video",
                    &["\"Resolution Scale\" = 150"],
                )
                .owns(config, &["Video/*"]),
            Kind::new("place", &[Tag::Place])
                .with(EMU, "", &["place = [\"NPUA80706_patch.yml\"]"])
                .owns(".config/rpcs3/patches/NPUA80706_patch.yml", &["*"]),
            Kind::new("game place", &[Tag::GamePlace])
                .with(
                    EMU,
                    "game.BLES00335",
                    &["place = [\"BLES00335_patch.yml\"]"],
                )
                .owns(".config/rpcs3/patches/BLES00335_patch.yml", &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(EMU, "game.BLES00335", &["enable = [\"60 FPS\"]"])
                .owns(".config/rpcs3/patch_config.yml", &["*"]),
        ],
        expected: vec![
            expected(&["global native"], config, "Core/PPU Threads", "4"),
            gone(&["unset"], config, "Core/PPU Debug"),
            expected(&["display"], config, "Video/Resolution Scale", "150"),
            expected(
                &["place"],
                ".config/rpcs3/patches/NPUA80706_patch.yml",
                "Version",
                "1.2",
            ),
            expected(
                &["game place"],
                ".config/rpcs3/patches/BLES00335_patch.yml",
                "Version",
                "1.2",
            ),
            expected(
                &["enable"],
                ".config/rpcs3/patch_config.yml",
                "PPU-499ef508be74e55261bf810e07271147e424cfd0/60 FPS/Fallout 3/BLES00335/01.61/Enabled",
                "true",
            ),
        ],
        refusals: vec![Refusal::new(
            "a key set globally and in a profile",
            &["display"],
            "may not also be set globally",
            vec![line(
                EMU,
                "\"config.yml\".Video",
                "\"Resolution Scale\" = 200",
            )],
        )],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
