use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, no_setup, qt};

const EMU: &str = "emulators/azahar.toml";
const MAIN: &str = "emukeep.toml";

const GUID: &str = "03008fe54c050000cc09000000006800";

pub fn target() -> Target {
    let config = ".config/azahar-emu/qt-config.ini";
    let game = ".config/azahar-emu/custom/0004000000033500.ini";
    let data = ".local/share/azahar-emu";
    Target {
        name: "azahar",
        home: "azahar-native",
        setup: no_setup,
        base: vec![line(EMU, "", "")],
        files: vec![("mods/Fresh/romfs/new.txt", "new\n")],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"qt-config.ini\".Renderer", &["frame_limit = 50"])
                .owns(config, &["Renderer/frame_limit*"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"qt-config.ini\".Miscellaneous",
                    &["log_filter = { unset = true }"],
                )
                .owns(config, &["Miscellaneous/log_filter*"]),
            Kind::new("display", &[Tag::Display])
                .with(MAIN, "profile.default", &["target = \"2160p\""])
                .with(
                    MAIN,
                    "profile.default.azahar.\"qt-config.ini\".Layout",
                    &["screen_gap = 4"],
                )
                .owns(config, &["Renderer/resolution_factor*", "Layout/*"])
                .owns(game, &["Renderer/resolution_factor*", "Layout/*"]),
            Kind::new("place", &[Tag::GamePlace])
                .with(EMU, "game.0004000000033500", &["place = [\"mods/Fresh\"]"])
                .owns(&format!("{data}/load/mods/0004000000033500/*"), &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(
                    EMU,
                    "game.0004000000033500",
                    &["enable = [\"Infinite health\"]"],
                )
                .owns(&format!("{data}/cheats/*"), &["*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.3ds", &[])
                .owns(config, &["Controls/*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(MAIN, "layout.3ds.game.0004000000033500", &["a = \"south\""]),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.0004000000033500.\"custom.ini\".Renderer",
                    &["resolution_factor = 2"],
                )
                .owns(game, &["Renderer/resolution_factor*"]),
        ],
        expected: [
            qt(&["global native"], config, "Renderer/frame_limit", "50").to_vec(),
            vec![
                gone(&["unset"], config, "Miscellaneous/log_filter"),
                gone(&["unset"], config, "Miscellaneous/log_filter\\default"),
            ],
            qt(&["display"], config, "Layout/screen_gap", "4").to_vec(),
            vec![expected(
                &["display"],
                config,
                "Renderer/resolution_factor",
                "9",
            )],
            vec![
                expected(
                    &["place"],
                    &format!("{data}/load/mods/0004000000033500/romfs/new.txt"),
                    "text",
                    "new\n",
                ),
                // Nintendo positions: A is the east button, 1.
                expected(
                    &["layout"],
                    config,
                    "Controls/profiles\\1\\button_a",
                    &format!("\"button:1,engine:sdl,guid:{GUID},port:0\""),
                ),
            ],
            qt(&["game native"], game, "Renderer/resolution_factor", "2").to_vec(),
        ]
        .concat(),
        refusals: vec![
            Refusal::new(
                "a global entry on a layout's key",
                &["layout"],
                "also written by layout",
                vec![line(
                    EMU,
                    "\"qt-config.ini\".Controls",
                    "\"profiles\\\\1\\\\button_a\" = \"x\"",
                )],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(
                    EMU,
                    "\"qt-config.ini\".Renderer",
                    "resolution_factor = 2",
                )],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(EMU, "\"qt-config.ini\".Layout", "screen_gap = 2")],
            ),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
