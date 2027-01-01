//! PPSSPP and PrimeHack, which are generic targets: their files are declared in the intent.

use super::{Kind, Refusal, Tag, Target, dualshock, expected, gone, line, no_setup};

const MAIN: &str = "emukeep.toml";

/// The section of a file, the intent's line, and the key it writes.
type Setting<'a> = (&'a str, &'a str, &'a str);

fn generic(
    name: &'static str,
    home: &'static str,
    file: &'static str,
    paths: (&str, &str),
    [native, unset, display]: [Setting<'_>; 3],
    values: (&str, &str),
) -> Target {
    let (logical, path) = paths;
    let content = path.rsplit_once('/').expect("a folder").0;
    let table = |section: &str| format!("\"{logical}\".{section}");
    let relative = path.trim_start_matches("~/");
    let folder = content.trim_start_matches("~/");
    Target {
        name,
        home,
        setup: no_setup,
        base: vec![
            line(file, "", &format!("content_dir = \"{content}/content\"")),
            line(
                file,
                "paths",
                &format!("\"{logical}\" = {{ path = \"{path}\", format = \"ini\" }}"),
            ),
        ],
        files: vec![("codes.ini", "_C0 60 fps\n")],
        kinds: vec![
            Kind::new("global native", &[Tag::Native])
                .with(file, &table(native.0), &[native.1])
                .owns(relative, &[native.2]),
            Kind::new("unset", &[Tag::Unset])
                .with(file, &table(unset.0), &[unset.1])
                .owns(relative, &[unset.2]),
            Kind::new("display", &[Tag::Display])
                .with(MAIN, "profile.default", &[])
                .with(
                    MAIN,
                    &format!("profile.default.{name}.{}", table(display.0)),
                    &[display.1],
                )
                .owns(relative, &[display.2]),
            Kind::new("place", &[Tag::Place])
                .with(file, "", &["place = [\"codes.ini\"]"])
                .owns(&format!("{folder}/content/*"), &["*"]),
        ],
        expected: vec![
            expected(&["global native"], relative, native.2, values.0),
            gone(&["unset"], relative, unset.2),
            expected(&["display"], relative, display.2, values.1),
            expected(
                &["place"],
                &format!("{folder}/content/codes.ini"),
                "/#",
                "_C0 60 fps",
            ),
        ],
        refusals: vec![Refusal::new(
            "a key set globally and in a profile",
            &["display"],
            "may not also be set globally",
            vec![line(file, &table(display.0), display.1)],
        )],
        kept: Vec::new(),
        pad: dualshock,
        docked: false,
    }
}

pub fn ppsspp() -> Target {
    generic(
        "ppsspp",
        "ppsspp",
        "emulators/ppsspp.toml",
        ("ppsspp.ini", "~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini"),
        [
            ("General", "EnableCheats = false", "/EnableCheats"),
            ("General", "UISound = { unset = true }", "/UISound"),
            (
                "Graphics",
                "InternalResolution = 4",
                "Graphics/InternalResolution",
            ),
        ],
        ("False", "4"),
    )
}

pub fn primehack() -> Target {
    generic(
        "primehack",
        "primehack",
        "emulators/primehack.toml",
        (
            "Dolphin.ini",
            "~/.var/app/io.github.shiiion.primehack/config/dolphin-emu/Dolphin.ini",
        ),
        [
            ("Core", "CPUThread = false", "Core/CPUThread"),
            (
                "Core",
                "AudioStretch = { unset = true }",
                "Core/AudioStretch",
            ),
            ("Core", "EmulationSpeed = 2", "Core/EmulationSpeed"),
        ],
        ("False", "2"),
    )
}
