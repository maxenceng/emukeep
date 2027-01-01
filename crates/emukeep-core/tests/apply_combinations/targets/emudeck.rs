use super::{Kind, Refusal, Tag, Target, dualshock, gone, line, no_setup, probe};

const MAIN: &str = "emukeep.toml";

pub fn target() -> Target {
    let json = ".config/EmuDeck/settings.json";
    let sh = ".config/EmuDeck/settings.sh";
    Target {
        name: "emudeck",
        home: "emudeck",
        setup: no_setup,
        base: Vec::new(),
        files: Vec::new(),
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(
                    MAIN,
                    "frontend.emudeck.\"settings.json\".automap",
                    &["dolphin = true"],
                )
                .owns(json, &["/automap/dolphin"])
                .owns(sh, &["/autoMapDolphin"]),
            Kind::new("unset", &[Tag::Unset])
                .with(
                    MAIN,
                    "frontend.emudeck.\"settings.sh\"",
                    &["system = { unset = true }"],
                )
                .owns(sh, &["/system"]),
            Kind::new("display", &[Tag::Display])
                .with(MAIN, "profile.default", &[])
                .with(
                    MAIN,
                    "profile.default.emudeck.\"settings.json\"",
                    &["bezels = false"],
                )
                .owns(json, &["/bezels"])
                .owns(sh, &["*"]),
        ],
        probes: vec![
            probe(&["global native"], json, "/automap/dolphin", "true"),
            probe(&["global native"], sh, "/autoMapDolphin", "true"),
            gone(&["unset"], sh, "/system"),
            probe(&["display"], json, "/bezels", "false"),
        ],
        refusals: vec![
            Refusal::new(
                "both keys of a mirrored pair",
                &["global native"],
                "which the intent sets too",
                vec![line(
                    MAIN,
                    "frontend.emudeck.\"settings.sh\"",
                    "autoMapDolphin = false",
                )],
            ),
            Refusal::new(
                "a key set globally and in a profile",
                &["display"],
                "may not also be set globally",
                vec![line(
                    MAIN,
                    "frontend.emudeck.\"settings.json\"",
                    "bezels = true",
                )],
            ),
        ],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}
