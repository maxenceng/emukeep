use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, no_setup};

const EMU: &str = "emulators/pcsx2.toml";
const MAIN: &str = "emukeep.toml";

pub fn target() -> Target {
    let config = ".config/PCSX2/inis/PCSX2.ini";
    let game = ".config/PCSX2/gamesettings/SLUS-21269_28703748.ini";
    let profile = ".config/PCSX2/inputprofiles/emukeep-ps2-SLUS-21269_28703748.ini";
    Target {
        name: "pcsx2",
        home: "pcsx2-native",
        setup: no_setup,
        base: vec![line(EMU, "", "")],
        files: vec![(
            "patches/bully.pnach",
            "gametitle=Bully\n\n[60 fps]\nauthor=a\npatch=1,EE,00000004,word,00000000\n",
        )],
        kinds: vec![
            Kind::new("global native", &[Tag::Native, Tag::PlugKey])
                .with(
                    EMU,
                    "\"PCSX2.ini\".\"EmuCore/GS\"",
                    &["VsyncEnable = false"],
                )
                .with(EMU, "\"PCSX2.ini\".Pad2", &["Type = \"DualShock2\""])
                .owns(config, &["EmuCore/GS/VsyncEnable", "Pad2/Type"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"PCSX2.ini\".EmuCore",
                    &["EnableDiscordPresence = { unset = true }"],
                )
                .owns(config, &["EmuCore/EnableDiscordPresence"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"2160p\"", "aspect = \"display\""],
                )
                .with(
                    MAIN,
                    "profile.default.pcsx2.\"PCSX2.ini\".\"EmuCore/GS\"",
                    &["ScreenshotQuality = 80"],
                )
                .owns(config, &["EmuCore/GS/*"])
                .owns(game, &["EmuCore/GS/*"]),
            Kind::new("place", &[Tag::GamePlace])
                .with(
                    EMU,
                    "game.SLUS-21269_28703748",
                    &["place = [\"patches/bully.pnach\"]"],
                )
                .owns(".config/PCSX2/patches/*", &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(EMU, "game.SCUS-97113_6F8545DB", &["enable = [\"60 fps\"]"])
                .owns(".config/PCSX2/gamesettings/SCUS-97113_6F8545DB.ini", &["*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.ps2", &[])
                .owns(config, &["Pad*", "InputSources/*", "Hotkeys/*"]),
            Kind::new("hotkeys", &[Tag::Hotkeys])
                .with(MAIN, "hotkeys", &[])
                .owns(config, &["Hotkeys/*", "InputSources/*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(
                    MAIN,
                    "layout.ps2.game.SLUS-21269_28703748",
                    &["cross = \"east\""],
                )
                .owns(game, &["Pad/*", "EmuCore/*"])
                .owns(
                    ".config/PCSX2/inputprofiles/emukeep-ps2-SLUS-21269_28703748*.ini",
                    &["*"],
                ),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.SLUS-21269_28703748.\"GameSettings.ini\".\"EmuCore/GS\"",
                    &["upscale_multiplier = 4"],
                )
                .with(
                    EMU,
                    "game.SLUS-21269_28703748.\"GameSettings.ini\".EmuCore",
                    &["InputProfileName = \"Handheld\""],
                )
                .owns(
                    game,
                    &[
                        "EmuCore/GS/upscale_multiplier",
                        "EmuCore/InputProfileName",
                        "EmuCore/",
                    ],
                ),
        ],
        expected: vec![
            expected(
                &["global native"],
                config,
                "EmuCore/GS/VsyncEnable",
                "false",
            ),
            gone(&["unset"], config, "EmuCore/EnableDiscordPresence"),
            expected(&["display"], config, "EmuCore/GS/ScreenshotQuality", "80"),
            expected(&["display"], config, "EmuCore/GS/AspectRatio", "Stretch"),
            expected(&["display"], config, "EmuCore/GS/upscale_multiplier", "6"),
            expected(
                &["place"],
                ".config/PCSX2/patches/SLUS-21269_28703748.pnach",
                "text",
                "gametitle=Bully\n\n[60 fps]\nauthor=a\npatch=1,EE,00000004,word,00000000\n",
            ),
            expected(
                &["enable"],
                ".config/PCSX2/gamesettings/SCUS-97113_6F8545DB.ini",
                "Patches/Enable",
                "60 fps",
            ),
            expected(&["layout"], config, "Pad1/Cross", "SDL-0/FaceSouth"),
            expected(&["layout"], config, "Pad2/Type", "None").with_pads(1),
            expected(&["layout"], config, "Pad2/Type", "DualShock2").with_pads(2),
            expected(&["layout"], config, "Pad2/Cross", "SDL-1/FaceSouth").with_pads(2),
            // The native entry wins on a plug key, whatever pads are connected.
            expected(&["global native"], config, "Pad2/Type", "DualShock2"),
            expected(
                &["hotkeys"],
                config,
                "Hotkeys/OpenPauseMenu",
                "SDL-0/Back & SDL-0/RightStick",
            ),
            expected(
                &["game layout"],
                game,
                "EmuCore/InputProfileName",
                "emukeep-ps2-SLUS-21269_28703748",
            ),
            expected(&["game layout"], profile, "Pad1/Cross", "SDL-0/FaceEast"),
            // A plug key's entry goes into a game's input profile too.
            expected(
                &["game layout", "global native"],
                profile,
                "Pad2/Type",
                "DualShock2",
            ),
            // A game's input profile holds the hotkeys too, which it is read with.
            expected(&["game layout", "hotkeys"], profile, "Hotkeys/", "[]"),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/LoadStateFromSlot",
                "SDL-0/Back & SDL-0/LeftShoulder",
            ),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/NextSaveStateSlot",
                "SDL-0/Start & SDL-0/RightShoulder",
            ),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/OpenPauseMenu",
                "SDL-0/Back & SDL-0/RightStick",
            ),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/PreviousSaveStateSlot",
                "SDL-0/Start & SDL-0/LeftShoulder",
            ),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/SaveStateToSlot",
                "SDL-0/Back & SDL-0/RightShoulder",
            ),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/ShutdownVM",
                "SDL-0/Back & SDL-0/Start",
            ),
            expected(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/ToggleTurbo",
                "SDL-0/Back & SDL-0/+RightTrigger",
            ),
            expected(&["game layout", "global native"], profile, "Pad2/", "[]"),
            expected(&["game native"], game, "EmuCore/GS/upscale_multiplier", "4"),
            expected(
                &["game native"],
                game,
                "EmuCore/InputProfileName",
                "Handheld",
            ),
        ],
        refusals: vec![
            Refusal::new(
                "a global entry on a layout's key",
                &["layout"],
                "also written by layout",
                vec![line(EMU, "\"PCSX2.ini\".Pad1", "Cross = \"x\"")],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(
                    EMU,
                    "\"PCSX2.ini\".\"EmuCore/GS\"",
                    "upscale_multiplier = 3",
                )],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(
                    EMU,
                    "\"PCSX2.ini\".\"EmuCore/GS\"",
                    "ScreenshotQuality = 70",
                )],
            ),
            Refusal::new(
                "a global entry on a hotkey's key",
                &["hotkeys"],
                "also written by",
                vec![line(
                    EMU,
                    "\"PCSX2.ini\".Hotkeys",
                    "ShutdownVM = \"Keyboard/Q\"",
                )],
            ),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
