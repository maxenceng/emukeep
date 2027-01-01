use std::path::Path;

use super::{Kind, Refusal, Tag, Target, dualshock, gone, line, probe, put};

const EMU: &str = "emulators/dolphin.toml";
const MAIN: &str = "emukeep.toml";

/// An empty `Hotkeys.ini`, so a native entry has a file to go to before any hotkey is written.
fn setup(home: &Path) {
    put(home, ".config/dolphin-emu/Hotkeys.ini", "[Hotkeys]\n");
}

pub fn target() -> Target {
    let main = ".config/dolphin-emu/Dolphin.ini";
    let gfx = ".config/dolphin-emu/GFX.ini";
    let pads = ".config/dolphin-emu/GCPadNew.ini";
    let remotes = ".config/dolphin-emu/WiimoteNew.ini";
    let hotkeys = ".config/dolphin-emu/Hotkeys.ini";
    let game = ".local/share/dolphin-emu/GameSettings/GALE01.ini";
    let profile = ".config/dolphin-emu/Profiles/GCPad/emukeep-gamecube-GALE01.ini";
    Target {
        name: "dolphin",
        home: "dolphin-native",
        setup,
        base: vec![line(EMU, "", "")],
        files: vec![("dolphin/codes.ini", "[Gecko]\n$Fly\n04000000 00000001\n")],
        kinds: vec![
            Kind::new("global native", &[Tag::Native, Tag::PlugKey])
                .with(EMU, "\"GFX.ini\".Settings", &["ShowFPS = true"])
                .with(EMU, "\"Dolphin.ini\".Core", &["SIDevice1 = 12"])
                .owns(gfx, &["Settings/ShowFPS"])
                .owns(main, &["Core/SIDevice1"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    EMU,
                    "\"GFX.ini\".Settings",
                    &["SWDrawEnd = { unset = true }"],
                )
                .owns(gfx, &["Settings/SWDrawEnd"]),
            Kind::new("display", &[Tag::Display])
                .with(
                    MAIN,
                    "profile.default",
                    &["target = \"2160p\"", "aspect = \"display\""],
                )
                .with(
                    MAIN,
                    "profile.default.dolphin.\"GFX.ini\".Enhancements",
                    &["MaxAnisotropy = 2"],
                )
                .owns(gfx, &["Settings/*", "Enhancements/*"])
                .owns(game, &["Video_Settings/*"]),
            Kind::new("place", &[Tag::GamePlace])
                .with(EMU, "game.GALE01", &["place = [\"dolphin/codes.ini\"]"])
                .owns(game, &["Gecko*"]),
            Kind::new("enable", &[Tag::GameEnable])
                .with(EMU, "game.GALE01", &["enable = [\"Trophy Viewer\"]"])
                .owns(game, &["Gecko_Enabled/*", "Gecko_Disabled/*"]),
            Kind::new("layout", &[Tag::Layout])
                .with(MAIN, "layout.gamecube", &["z = \"l1\""])
                .with(MAIN, "layout.wii", &["nintendo = \"labels\""])
                .owns(main, &["Core/SIDevice*"])
                .owns(pads, &["*"])
                .owns(remotes, &["*"]),
            Kind::new("hotkeys", &[Tag::Hotkeys])
                .with(MAIN, "hotkeys", &[])
                .owns(hotkeys, &["*"]),
            Kind::new("game layout", &[Tag::GameLayout])
                .requires("layout")
                .with(MAIN, "layout.gamecube.game.GALE01", &["a = \"east\""])
                .owns(game, &["Controls/*"])
                .owns(
                    ".config/dolphin-emu/Profiles/GCPad/emukeep-gamecube-GALE01*.ini",
                    &["*"],
                ),
            Kind::new("game native", &[Tag::GameNative])
                .with(
                    EMU,
                    "game.GALE01.\"GameSettings.ini\".Video_Settings",
                    &["MSAA = 2"],
                )
                .with(
                    EMU,
                    "game.GALE01.\"GameSettings.ini\".Controls",
                    &["PadProfile1 = \"GC_xbox_layout\""],
                )
                .owns(game, &["*"]),
        ],
        probes: vec![
            probe(&["global native"], gfx, "Settings/ShowFPS", "True"),
            probe(&["global native"], main, "Core/SIDevice1", "12"),
            gone(&["unset"], gfx, "Settings/SWDrawEnd"),
            probe(&["display"], gfx, "Enhancements/MaxAnisotropy", "2"),
            probe(&["display"], gfx, "Settings/AspectRatio", "3"),
            probe(&["display"], gfx, "Settings/InternalResolution", "5"),
            probe(&["layout"], pads, "GCPad1/Buttons/Z", "`Shoulder L`"),
            probe(
                &["layout"],
                remotes,
                "Wiimote1/Classic/Buttons/A",
                "`Button S`",
            ),
            probe(&["layout"], pads, "GCPad2/Device", "SDL/1/PS4 Controller").with_pads(2),
            probe(&["layout"], main, "Core/SIDevice1", "0").with_pads(1),
            probe(&["layout"], main, "Core/SIDevice1", "6").with_pads(2),
            // The native entry wins on a plug key, whatever pads are connected.
            probe(&["global native"], main, "Core/SIDevice1", "12"),
            probe(
                &["hotkeys"],
                hotkeys,
                "Hotkeys/General/Exit",
                "@(`Back`+`Start`)",
            ),
            probe(
                &["game layout"],
                game,
                "Controls/PadProfile1",
                "emukeep-gamecube-GALE01",
            ),
            probe(&["game layout"], profile, "Profile/Buttons/A", "`Button E`"),
            probe(&["game native"], game, "Video_Settings/MSAA", "2"),
            // A game's own native entry wins over its layout.
            probe(
                &["game native"],
                game,
                "Controls/PadProfile1",
                "GC_xbox_layout",
            ),
        ],
        refusals: vec![
            Refusal::new(
                "a global entry on a layout's key",
                &["layout"],
                "also written by layout",
                vec![line(
                    EMU,
                    "\"GCPadNew.ini\".GCPad1",
                    "\"Buttons/A\" = \"x\"",
                )],
            ),
            Refusal::new(
                "a global entry on a display key",
                &["display"],
                "also written by display profile",
                vec![line(EMU, "\"GFX.ini\".Settings", "InternalResolution = 2")],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(EMU, "\"GFX.ini\".Enhancements", "MaxAnisotropy = 1")],
            ),
            Refusal::new(
                "a global entry on a hotkey's key",
                &["hotkeys"],
                "also written by",
                vec![line(
                    EMU,
                    "\"Hotkeys.ini\".Hotkeys",
                    "\"General/Exit\" = \"Q\"",
                )],
            ),
        ],
        // A GameCube adapter in a port stays, whatever pads are connected.
        kept: vec![(".config/dolphin-emu/Dolphin.ini", "Core/SIDevice1", "12")],
        pad: dualshock,
        docked: false,
    }
}
