use std::path::Path;

use super::{Kind, Refusal, Tag, Target, dualshock, edit, expected, gone, line, put};

const EMU: &str = "emulators/retroarch.toml";
const MAIN: &str = "emukeep.toml";

/// SDL's joypad driver, which layouts bind for, and an override for the game with a layout of its
/// own, which RetroArch writes it into.
fn setup(home: &Path) {
    edit(
        home,
        ".config/retroarch/retroarch.cfg",
        "input_player1_a_btn = \"0\"\n",
        "input_joypad_driver = \"sdl2\"\ninput_player1_a = \"x\"\ninput_player1_a_btn = \"0\"\n",
    );
    put(
        home,
        ".config/retroarch/config/Flycast/Crazy Taxi.cfg",
        "video_vsync = \"true\"\n",
    );
}

pub fn target() -> Target {
    let config = ".config/retroarch/retroarch.cfg";
    let overrides = ".config/retroarch/config/Flycast/Crazy Taxi.cfg";
    let options = ".config/retroarch/config/Flycast/Crazy Taxi.opt";
    Target {
        name: "retroarch",
        home: "retroarch-native",
        setup,
        base: vec![line(EMU, "", "")],
        files: vec![(
            "Flycast/fly.cht",
            "cheats = 1\n\ncheat0_desc = \"Fly\"\ncheat0_code = \"11111111 22222222\"\ncheat0_enable = false\n",
        )],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"retroarch.cfg\"", &["video_fullscreen = false"])
                .owns(config, &["/video_fullscreen"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"retroarch.cfg\"",
                    &["audio_driver = { unset = true }"],
                )
                .owns(config, &["/audio_driver"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"1440p\"", "aspect = \"display\""],
                )
                .with(
                    MAIN,
                    "profile.default.retroarch.\"retroarch.cfg\"",
                    &["video_vsync = false"],
                )
                .owns(config, &["/video_vsync", "/aspect_ratio_index"])
                .owns(
                    ".config/retroarch/config/*",
                    &["/*_internal_resolution", "/mupen64plus-*screensize"],
                ),
            Kind::new("place", &[Tag::GamePlace])
                .with(
                    EMU,
                    "game.\"Crazy Taxi\"",
                    &["place = [\"Flycast/fly.cht\"]"],
                )
                .owns(".config/retroarch/cheats/*", &["*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.retropad", &[])
                .owns(config, &["/input_*"]),
            Kind::new("hotkeys", &[Tag::Hotkeys])
                .with(MAIN, "hotkeys", &[])
                .owns(config, &["/input_*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(
                    MAIN,
                    "layout.retropad.game.\"Crazy Taxi\"",
                    &["a = \"south\""],
                )
                .owns(overrides, &["/input_*"]),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.\"Crazy Taxi\".\"Flycast.cfg\"",
                    &["input_player1_a_btn = \"7\""],
                )
                .with(
                    EMU,
                    "game.\"Crazy Taxi\".\"Flycast.opt\"",
                    &["reicast_texupscale = \"2\""],
                )
                .owns(overrides, &["/input_player1_a_btn"])
                .owns(options, &["*"]),
        ],
        expected: vec![
            expected(&["global native"], config, "/video_fullscreen", "\"false\""),
            gone(&["unset"], config, "/audio_driver"),
            expected(&["display"], config, "/video_vsync", "\"false\""),
            expected(&["display"], config, "/aspect_ratio_index", "\"24\""),
            expected(
                &["display"],
                ".config/retroarch/config/Flycast/Flycast.opt",
                "/reicast_internal_resolution",
                "\"1920x1440\"",
            ),
            expected(
                &["place"],
                ".config/retroarch/cheats/Flycast/Crazy Taxi.cht",
                "text",
                "cheats = 1\n\ncheat0_desc = \"Fly\"\ncheat0_code = \"11111111 22222222\"\ncheat0_enable = false\n",
            ),
            // Nintendo positions: A is the east button, 1.
            expected(&["layout"], config, "/input_player1_a_btn", "\"1\""),
            expected(&["layout"], config, "/input_player2_a_btn", "\"1\"").with_pads(2),
            expected(&["hotkeys"], config, "/input_exit_emulator_btn", "\"6\""),
            expected(&["game layout"], overrides, "/input_player1_a_btn", "\"0\""),
            // A game's own file takes the profile's resolution beside its own entries.
            expected(
                &["display", "game native"],
                options,
                "/reicast_internal_resolution",
                "\"1920x1440\"",
            ),
            // A game's own native entry wins over its layout.
            expected(&["game native"], overrides, "/input_player1_a_btn", "\"7\""),
            expected(&["game native"], options, "/reicast_texupscale", "\"2\""),
        ],
        refusals: vec![
            Refusal::new(
                "a global entry on a layout's key",
                &["layout"],
                "also written by layout",
                vec![line(
                    EMU,
                    "\"retroarch.cfg\"",
                    "input_player1_a_btn = \"5\"",
                )],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(EMU, "\"retroarch.cfg\"", "aspect_ratio_index = \"1\"")],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(EMU, "\"retroarch.cfg\"", "video_vsync = true")],
            ),
            Refusal::new(
                "a global entry on a hotkey's key",
                &["hotkeys"],
                "also written by",
                vec![line(
                    EMU,
                    "\"retroarch.cfg\"",
                    "input_exit_emulator_btn = \"3\"",
                )],
            ),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
