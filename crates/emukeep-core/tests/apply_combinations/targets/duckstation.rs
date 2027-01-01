use super::{Kind, Refusal, Tag, Target, dualshock, gone, line, no_setup, probe};

const EMU: &str = "emulators/duckstation.toml";
const MAIN: &str = "emukeep.toml";

pub fn target() -> Target {
    let config = ".local/share/duckstation/settings.ini";
    let game = ".local/share/duckstation/gamesettings/SLUS-00594.ini";
    let profile = ".local/share/duckstation/inputprofiles/emukeep-ps1-SLUS-00594.ini";
    Target {
        name: "duckstation",
        home: "duckstation-native",
        setup: no_setup,
        base: vec![line(EMU, "", "")],
        files: vec![("patches/SCUS-94164.cht", "[Fresh Patch]\n80010000 0000\n")],
        kinds: vec![
            Kind::new("global native", &[Tag::Native, Tag::PlugKey])
                .with(EMU, "\"settings.ini\".GPU", &["PGXPEnable = true"])
                .with(
                    EMU,
                    "\"settings.ini\".Pad2",
                    &["Type = \"AnalogController\""],
                )
                .owns(config, &["GPU/PGXPEnable", "Pad2/Type"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"settings.ini\".Console",
                    &["Region = { unset = true }"],
                )
                .owns(config, &["Console/Region"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"2160p\"", "aspect = \"display\""],
                )
                .with(
                    MAIN,
                    "profile.default.duckstation.\"settings.ini\".GPU",
                    &["TextureFilter = \"Bilinear\""],
                )
                .owns(config, &["GPU/*", "Display/*"])
                .owns(game, &["GPU/*", "Display/*"]),
            Kind::new("place", &[Tag::GamePlace])
                .with(
                    EMU,
                    "game.SCUS-94164",
                    &["place = [\"patches/SCUS-94164.cht\"]"],
                )
                .owns(".local/share/duckstation/patches/*", &["*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(EMU, "game.SLUS-00594", &["enable = [\"Infinite Health\"]"])
                .owns(game, &["Cheats/*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.ps1", &[])
                .owns(
                    config,
                    &["Pad*", "InputSources/*", "Hotkeys/*", "ControllerPorts/*"],
                ),
            Kind::new("hotkeys", &[Tag::Hotkeys])
                .with(MAIN, "hotkeys", &[])
                .owns(config, &["Hotkeys/*", "InputSources/*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(MAIN, "layout.ps1.game.SLUS-00594", &["cross = \"east\""])
                .owns(game, &["ControllerPorts/*", "Pad*", "Main/*"])
                .owns(
                    ".local/share/duckstation/inputprofiles/emukeep-ps1-SLUS-00594*.ini",
                    &["*"],
                ),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.SLUS-00594.\"GameSettings.ini\".GPU",
                    &["ResolutionScale = 2"],
                )
                .with(
                    EMU,
                    "game.SLUS-00594.\"GameSettings.ini\".ControllerPorts",
                    &["InputProfileName = \"Handheld\""],
                )
                .owns(game, &["*"]),
        ],
        probes: vec![
            probe(&["global native"], config, "GPU/PGXPEnable", "true"),
            gone(&["unset"], config, "Console/Region"),
            probe(&["display"], config, "GPU/TextureFilter", "Bilinear"),
            probe(
                &["display"],
                config,
                "Display/AspectRatio",
                "Stretch To Fill",
            ),
            probe(&["display"], config, "GPU/ResolutionScale", "9"),
            probe(
                &["place"],
                ".local/share/duckstation/patches/SCUS-94164.cht",
                "text",
                "[Fresh Patch]\n80010000 0000\n",
            ),
            probe(&["enable"], game, "Cheats/Enable", "Infinite Health"),
            probe(&["enable"], game, "Cheats/EnableCheats", "true"),
            probe(&["layout"], config, "Pad1/Cross", "SDL-0/FaceSouth"),
            probe(&["layout"], config, "Pad2/Type", "None").with_pads(1),
            probe(&["layout"], config, "Pad2/Type", "AnalogController").with_pads(2),
            probe(&["layout"], config, "Pad2/Cross", "SDL-1/FaceSouth").with_pads(2),
            // The native entry wins on a plug key, whatever pads are connected.
            probe(&["global native"], config, "Pad2/Type", "AnalogController"),
            probe(
                &["hotkeys"],
                config,
                "Hotkeys/PowerOff",
                "SDL-0/Back & SDL-0/Start",
            ),
            probe(
                &["game layout"],
                game,
                "ControllerPorts/InputProfileName",
                "emukeep-ps1-SLUS-00594",
            ),
            probe(&["game layout"], profile, "Pad1/Cross", "SDL-0/FaceEast"),
            probe(
                &["game layout", "global native"],
                profile,
                "Pad2/Type",
                "AnalogController",
            ),
            // A game's input profile holds the hotkeys too, which it is read with.
            probe(&["game layout", "hotkeys"], profile, "Hotkeys/", "[]"),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/LoadSelectedSaveState",
                "SDL-0/Back & SDL-0/LeftShoulder",
            ),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/OpenPauseMenu",
                "SDL-0/Back & SDL-0/RightStick",
            ),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/PowerOff",
                "SDL-0/Back & SDL-0/Start",
            ),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/SaveSelectedSaveState",
                "SDL-0/Back & SDL-0/RightShoulder",
            ),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/SelectNextSaveStateSlot",
                "SDL-0/Start & SDL-0/RightShoulder",
            ),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/SelectPreviousSaveStateSlot",
                "SDL-0/Start & SDL-0/LeftShoulder",
            ),
            probe(
                &["game layout", "hotkeys"],
                profile,
                "Hotkeys/ToggleFastForward",
                "SDL-0/Back & SDL-0/+RightTrigger",
            ),
            probe(&["game layout", "global native"], profile, "Pad2/", "[]"),
            probe(&["game native"], game, "GPU/ResolutionScale", "2"),
            // A game's own native entry wins over its layout.
            probe(
                &["game native"],
                game,
                "ControllerPorts/InputProfileName",
                "Handheld",
            ),
        ],
        refusals: vec![
            Refusal::new(
                "a global entry on a layout's key",
                &["layout"],
                "also written by layout",
                vec![line(EMU, "\"settings.ini\".Pad1", "Cross = \"x\"")],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(EMU, "\"settings.ini\".GPU", "ResolutionScale = 3")],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(
                    EMU,
                    "\"settings.ini\".GPU",
                    "TextureFilter = \"Nearest\"",
                )],
            ),
            Refusal::new(
                "a global entry on a hotkey's key",
                &["hotkeys"],
                "also written by",
                vec![line(
                    EMU,
                    "\"settings.ini\".Hotkeys",
                    "PowerOff = \"Keyboard/Q\"",
                )],
            ),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
