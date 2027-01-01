use super::{Kind, Refusal, Tag, Target, dualshock, expected, line, no_setup};

const EMU: &str = "emulators/ryubing.toml";
const MAIN: &str = "emukeep.toml";

pub fn target() -> Target {
    let config = ".config/Ryujinx/Config.json";
    let game = ".config/Ryujinx/games/01007300020fa000/Config.json";
    let mods = ".config/Ryujinx/mods/contents/01007300020fa000";
    let title = ".config/Ryujinx/games/01007300020fa000";
    Target {
        name: "ryubing",
        home: "ryubing-native",
        setup: no_setup,
        base: vec![line(EMU, "", "")],
        files: vec![("mods/Fresh/exefs/main.pchtxt", "a patch\n")],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"Config.json\"", &["audio_volume = 0.5"])
                .owns(config, &["/audio_volume"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"1440p\"", "docked = false"],
                )
                .with(
                    MAIN,
                    "profile.default.ryubing.\"Config.json\"",
                    &["anti_aliasing = \"Fxaa\""],
                )
                .owns(config, &["/res_scale*", "/docked_mode", "/anti_aliasing"])
                .owns(game, &["/res_scale*", "/docked_mode", "/anti_aliasing"]),
            Kind::new("place", &[Tag::GamePlace])
                .with(EMU, "game.01007300020fa000", &["place = [\"mods/Fresh\"]"])
                .owns(&format!("{mods}/Fresh/*"), &["*"])
                .owns(&format!("{title}/mods.json"), &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(
                    EMU,
                    "game.01007300020fa000",
                    &["enable = [\"Infinite HP\"]"],
                )
                .owns(&format!("{title}/mods.json"), &["*"])
                .owns(&format!("{mods}/cheats/enabled.txt"), &["*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.switch", &[])
                .owns(
                    config,
                    &["/input_config*", "/use_input_global_config", "/docked_mode"],
                )
                .owns(
                    game,
                    &["/input_config*", "/use_input_global_config", "/docked_mode"],
                ),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(
                    MAIN,
                    "layout.switch.game.01007300020fa000",
                    &["a = \"south\""],
                )
                .owns(
                    game,
                    &["/input_config*", "/use_input_global_config", "/docked_mode"],
                )
                .owns(".config/Ryujinx/profiles/controller/*", &["*"]),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.01007300020fa000.\"Config.json\"",
                    &["audio_volume = 0.25", "use_input_global_config = true"],
                )
                .owns(game, &["/audio_volume", "/use_input_global_config"]),
        ],
        expected: vec![
            expected(&["global native"], config, "/audio_volume", "0.5"),
            expected(&["display"], config, "/res_scale", "2"),
            expected(&["display"], config, "/docked_mode", "false"),
            expected(&["display"], config, "/anti_aliasing", "\"Fxaa\""),
            expected(
                &["place"],
                &format!("{mods}/Fresh/exefs/main.pchtxt"),
                "text",
                "a patch\n",
            ),
            // The cheats a game's `enable` names are the ones that are on.
            expected(
                &["enable"],
                &format!("{mods}/cheats/enabled.txt"),
                "text",
                "0123456789ABCDEF-<Infinite HP Cheat>\n",
            ),
            expected(
                &["layout"],
                config,
                "/input_config/0/id",
                "\"0-00000003-054c-0000-cc09-000000006800\"",
            ),
            expected(
                &["layout"],
                config,
                "/input_config/1/id",
                "\"1-00000003-054c-0000-cc09-000000006800\"",
            )
            .with_pads(2),
            expected(&["game layout"], game, "/use_input_global_config", "false"),
            // Nintendo positions, by SDL's labels: a game's `a = "south"` is the pad's A.
            expected(
                &["game layout"],
                game,
                "/input_config/0/right_joycon/button_a",
                "\"A\"",
            ),
            expected(&["game native"], game, "/audio_volume", "0.25"),
            // A game's own file takes the profile's values beside its own entries.
            expected(
                &["display", "game native"],
                game,
                "/anti_aliasing",
                "\"Fxaa\"",
            ),
            expected(&["display", "game native"], game, "/docked_mode", "false"),
            expected(&["display", "game native"], game, "/res_scale", "2"),
            // A game's own native entry wins over its layout.
            expected(&["game native"], game, "/use_input_global_config", "true"),
        ],
        refusals: vec![
            Refusal::new(
                "an unset, which Ryubing would read as zero",
                &[],
                "cannot be unset",
                vec![line(
                    EMU,
                    "\"Config.json\"",
                    "system_time_offset = { unset = true }",
                )],
            ),
            Refusal::new(
                "a global entry on a layout's key",
                &["layout"],
                "also written by layout",
                vec![line(EMU, "\"Config.json\"", "input_config = \"x\"")],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(EMU, "\"Config.json\"", "res_scale = 3")],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(EMU, "\"Config.json\"", "anti_aliasing = \"None\"")],
            ),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: true,
    }
}
