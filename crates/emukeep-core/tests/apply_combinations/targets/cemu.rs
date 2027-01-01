use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, no_setup};

const EMU: &str = "emulators/cemu.toml";
const MAIN: &str = "emukeep.toml";

pub fn target() -> Target {
    let config = ".config/Cemu/settings.xml";
    let game = ".config/Cemu/gameProfiles/00050000101c9500.ini";
    let profiles = ".config/Cemu/controllerProfiles";
    let pad0 = &format!("{profiles}/controller0.xml");
    let pad1 = &format!("{profiles}/controller1.xml");
    let profile = &format!("{profiles}/emukeep-wiiu-00050000101c9500.xml");
    Target {
        name: "cemu",
        home: "cemu-native",
        setup: no_setup,
        base: vec![line(EMU, "", "")],
        files: vec![(
            "Fresh/rules.txt",
            "[Definition]\ntitleIds = 00050000101c9500\nname = Fresh\npath = \"Fresh\"\nversion = 7\n",
        )],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(EMU, "\"settings.xml\".content", &["fullscreen = true"])
                .owns(config, &["/content[0]/fullscreen[0]"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"settings.xml\".content",
                    &["vk_warning = { unset = true }"],
                )
                .owns(config, &["/content[0]/vk_warning[0]*"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"1080p\"", "aspect = \"display\""],
                )
                .with(
                    MAIN,
                    "profile.default.cemu.\"settings.xml\".content",
                    &["logflag = 1"],
                )
                .owns(
                    config,
                    &[
                        "/content[0]/logflag[0]",
                        "/content[0]/GraphicPack[0]/Entry[0]/Preset[*",
                    ],
                ),
            Kind::new("place", &[Tag::Place])
                .with(EMU, "", &["place = [\"Fresh\"]"])
                .owns(".local/share/Cemu/graphicPacks/Fresh/*", &["*"]),
            Kind::new("enable", &[Tag::Enable])
                .with(EMU, "", &["enable = [\"Alpha\", \"Beta\"]"])
                .owns(config, &["/content[0]/GraphicPack[0]/Entry[1]/@disabled"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.wiiu", &[])
                .owns(".config/Cemu/controllerProfiles/*", &["*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(
                    MAIN,
                    "layout.wiiu.game.00050000101c9500",
                    &["a = \"south\""],
                )
                .owns(game, &["Controller/*"])
                .owns(
                    ".config/Cemu/controllerProfiles/emukeep-wiiu-00050000101c9500.xml",
                    &["*"],
                ),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.00050000101c9500.\"gameProfile.ini\".CPU",
                    &["threadQuantum = 45000"],
                )
                .with(
                    EMU,
                    "game.00050000101c9500.\"gameProfile.ini\".Controller",
                    &["controller1 = \"mine\""],
                )
                .owns(game, &["CPU/*", "Controller/*"]),
        ],
        expected: vec![
            expected(
                &["global native"],
                config,
                "/content[0]/fullscreen[0]",
                "true",
            ),
            gone(&["unset"], config, "/content[0]/vk_warning[0]"),
            expected(&["display"], config, "/content[0]/logflag[0]", "1"),
            expected(
                &["place"],
                ".local/share/Cemu/graphicPacks/Fresh/rules.txt",
                "text",
                "[Definition]\ntitleIds = 00050000101c9500\nname = Fresh\npath = \"Fresh\"\nversion = 7\n",
            ),
            // Beta is the second entry, which was off; the display profile chooses Alpha's
            // resolution once the intent turns Alpha on.
            expected(
                &["enable"],
                config,
                "/content[0]/GraphicPack[0]/Entry[1]/@filename",
                "graphicPacks/downloadedGraphicPacks/Beta/rules.txt",
            ),
            gone(
                &["enable"],
                config,
                "/content[0]/GraphicPack[0]/Entry[1]/@disabled",
            ),
            expected(
                &["enable", "display"],
                config,
                "/content[0]/GraphicPack[0]/Entry[0]/Preset[0]/preset[0]",
                "1920x1080 (Full HD)",
            ),
            // Nintendo positions: the GamePad's A is the east button, 1.
            expected(
                &["layout"],
                pad0,
                "/emulated_controller[0]/controller[0]/mappings[0]/entry[0]/button[0]",
                "1",
            ),
            expected(
                &["layout"],
                pad1,
                "/emulated_controller[0]/type[0]",
                "Wii U Pro Controller",
            )
            .with_pads(2),
            expected(
                &["game layout"],
                game,
                "Controller/controller1",
                "emukeep-wiiu-00050000101c9500",
            ),
            expected(
                &["game layout"],
                profile,
                "/emulated_controller[0]/controller[0]/mappings[0]/entry[0]/button[0]",
                "0",
            ),
            expected(&["game native"], game, "CPU/threadQuantum", "45000"),
            // A game's own native entry wins over its layout.
            expected(&["game native"], game, "Controller/controller1", "mine"),
        ],
        refusals: vec![
            Refusal::new(
                "a global entry on a controller profile",
                &["layout"],
                "also written by layout",
                vec![line(
                    EMU,
                    "\"controllerProfiles/controller0.xml\".\"emulated_controller\"",
                    "type = \"x\"",
                )],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(EMU, "\"settings.xml\".content", "logflag = 2")],
            ),
            Refusal::new(
                "a preset the display profile chooses",
                &["display"],
                "chooses too",
                vec![line(
                    EMU,
                    "",
                    "enable = [{ name = \"Alpha\", presets = { Resolution = \"1280x720 (HD)\" } }]",
                )],
            )
            .without("enable"),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
