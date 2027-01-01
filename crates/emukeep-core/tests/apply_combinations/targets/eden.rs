use emukeep_core::controllers::{ConnectedPad, SdlGuid};

use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, no_setup, qt};

const EMU: &str = "emulators/eden.toml";
const MAIN: &str = "emukeep.toml";

/// The pad as Eden's own SDL lists it: over Bluetooth, under SDL3's bus number.
fn pad(order: usize) -> ConnectedPad {
    let mut pad = dualshock(order);
    pad.guid = SdlGuid::parse("05008fe54c050000cc09000000006800").expect("a GUID");
    pad
}

const GUID: &str = "050000004c050000cc09000000006800";

/// Eden's line for button `number` of the pad on `port`.
fn button(port: usize, number: u8) -> String {
    format!("\"engine:sdl,port:{port},guid:{GUID},button:{number}\"")
}

pub fn target() -> Target {
    let input = ".config/eden/input/emukeep-switch-01007300020FA000.ini";
    let config = ".config/eden/qt-config.ini";
    let game = ".config/eden/custom/01007300020FA000.ini";
    Target {
        name: "eden",
        home: "eden-native",
        setup: no_setup,
        base: vec![line(EMU, "", "")],
        files: vec![("mods/Fresh/exefs/main.pchtxt", "a patch\n")],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"qt-config.ini\".Renderer", &["gpu_accuracy = 2"])
                .owns(config, &["Renderer/gpu_accuracy*"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"qt-config.ini\".Cpu",
                    &["fast_cpu_time = { unset = true }"],
                )
                .owns(config, &["Cpu/fast_cpu_time*"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"2160p\"", "docked = false"],
                )
                .with(
                    MAIN,
                    "profile.default.eden.\"qt-config.ini\".Renderer",
                    &["use_vsync = 1"],
                )
                .owns(
                    config,
                    &[
                        "Renderer/resolution_setup*",
                        "Renderer/use_vsync*",
                        "System/use_docked_mode*",
                    ],
                )
                .owns(
                    game,
                    &[
                        "Renderer/resolution_setup*",
                        "Renderer/use_vsync*",
                        "System/use_docked_mode*",
                    ],
                ),
            Kind::new("place", &[Tag::GamePlace])
                .with(EMU, "game.01007300020FA000", &["place = [\"mods/Fresh\"]"])
                .owns("*load/01007300020FA000/Fresh/*", &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(EMU, "game.01007300020FA000", &["enable = [\"ModA\"]"])
                .owns(config, &["DisabledAddOns/*"])
                .owns(game, &["DisabledAddOns/*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.switch", &[])
                .owns(config, &["Controls/*"]),
            Kind::new("hotkeys", &[Tag::Hotkeys])
                .with(MAIN, "hotkeys", &[])
                .owns(config, &["UI/Shortcuts*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(
                    MAIN,
                    "layout.switch.game.01007300020FA000",
                    &["a = \"south\""],
                )
                .owns(game, &["Controls/*"])
                .owns(
                    ".config/eden/input/emukeep-switch-01007300020FA000*.ini",
                    &["*"],
                ),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.01007300020FA000.\"custom.ini\".Renderer",
                    &["gpu_accuracy = 0"],
                )
                .with(
                    EMU,
                    "game.01007300020FA000.\"custom.ini\".Controls",
                    &[
                        "player_1_connected = false",
                        "player_0_profile_name = \"Handheld\"",
                    ],
                )
                .owns(
                    game,
                    &["Renderer/gpu_accuracy*", "Controls/player_*", "Controls/"],
                ),
        ],
        expected: [
            qt(&["global native"], config, "Renderer/gpu_accuracy", "2").to_vec(),
            vec![
                gone(&["unset"], config, "Cpu/fast_cpu_time"),
                gone(&["unset"], config, "Cpu/fast_cpu_time\\default"),
            ],
            qt(&["display"], config, "Renderer/use_vsync", "1").to_vec(),
            qt(&["display"], config, "System/use_docked_mode", "0").to_vec(),
            qt(&["display"], config, "Renderer/resolution_setup", "7").to_vec(),
            vec![
                expected(
                    &["place"],
                    ".local/share/eden/load/01007300020FA000/Fresh/exefs/main.pchtxt",
                    "text",
                    "a patch\n",
                ),
                expected(&["enable"], config, "DisabledAddOns/1\\disabled\\size", "1"),
                expected(
                    &["enable"],
                    config,
                    "DisabledAddOns/1\\disabled\\1\\d",
                    "ModB",
                ),
                // Nintendo positions: A is the east button, 1.
                expected(
                    &["layout"],
                    config,
                    "Controls/player_0_button_a",
                    &button(0, 1),
                ),
                expected(
                    &["layout"],
                    config,
                    "Controls/player_1_button_a",
                    &button(1, 1),
                )
                .with_pads(2),
                expected(&["layout"], config, "Controls/player_1_connected", "true").with_pads(2),
                // The quit hotkey is the Switch buttons the layout makes of Share and Options.
                expected(
                    &["layout", "hotkeys"],
                    config,
                    "UI/Shortcuts\\Main%20Window\\Exit%20Eden\\Controller_KeySeq",
                    "Minus+Plus",
                ),
                expected(
                    &["layout", "hotkeys"],
                    config,
                    "UI/Shortcuts\\Main%20Window\\Exit%20Eden\\Controller_KeySeq\\default",
                    "false",
                ),
            ],
            qt(
                &["game layout"],
                game,
                "Controls/player_0_profile_name",
                "emukeep-switch-01007300020FA000",
            )
            .to_vec(),
            qt(&["game layout"], input, "Controls/button_a", &button(0, 0)).to_vec(),
            qt(&["game native"], game, "Renderer/gpu_accuracy", "0").to_vec(),
            qt(
                &["game native"],
                game,
                "Controls/player_1_connected",
                "false",
            )
            .to_vec(),
            // A game's own native entry wins over its layout.
            qt(
                &["game native"],
                game,
                "Controls/player_0_profile_name",
                "Handheld",
            )
            .to_vec(),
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
                    "player_0_button_a = \"x\"",
                )],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(
                    EMU,
                    "\"qt-config.ini\".Renderer",
                    "resolution_setup = 2",
                )],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(EMU, "\"qt-config.ini\".Renderer", "use_vsync = 0")],
            ),
            Refusal::new(
                "a global entry on a key enabling rewrites",
                &["enable"],
                "rewritten by enabling content",
                vec![line(EMU, "\"qt-config.ini\".DisabledAddOns", "size = 3")],
            ),
            Refusal::new(
                "a global entry on a hotkey's key",
                &["hotkeys"],
                "also written by",
                vec![line(
                    EMU,
                    "\"qt-config.ini\".UI",
                    "\"Shortcuts\\\\Main%20Window\\\\Exit%20Eden\\\\Controller_KeySeq\" = \"X+Y\"",
                )],
            ),
        ],
        // A game's `connected = false` is the person's or the intent's, and the layout's plugging
        // leaves it.
        kept: vec![(
            ".config/eden/custom/01007300020FA000.ini",
            "Controls/player_1_connected",
            "false",
        )],
        pad,
        docked: true,
    }
}
