//! The generic file adapter runs the adapter contract on RPCS3, PPSSPP, PrimeHack and shadPS4.

mod support;

use emukeep_core::intent::{NativeKey, Value};
use support::contract::{Case, FakeProcesses, run};
use support::homes::adapter_for;

fn key(file: &str, section: &str, key: &str) -> NativeKey {
    NativeKey::new(file, Some(section), key)
}

fn contract(fixture: &str, emulator_toml: &str, case: &Case) {
    run(fixture, case, |home| {
        adapter_for(case.target, emulator_toml, home.path())
    });
}

#[test]
fn rpcs3_yaml_config_meets_the_contract() {
    let toml = "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
                [process]\nname = \"rpcs3\"\n";
    contract(
        "rpcs3",
        toml,
        &Case {
            target: "rpcs3",
            file: "config.yml",
            relative_path: ".config/rpcs3/config.yml",
            change: (
                key("config.yml", "Video", "Resolution Scale"),
                Value::Integer(150),
            ),
            add: (
                key("config.yml", "Video", "Emukeep Test"),
                Value::Boolean(true),
            ),
            remove: key("config.yml", "Video", "Second Frame Limit"),
            absent: key("config.yml", "Video", "Emukeep Absent"),
            running: FakeProcesses {
                names: vec!["bash", "rpcs3"],
                flatpak: vec![],
            },
            idle: FakeProcesses {
                names: vec!["bash"],
                flatpak: vec![],
            },
        },
    );
}

#[test]
fn ppsspp_ini_config_meets_the_contract() {
    let toml = "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini\", format = \"ini\" }\n\
                [process]\nname = \"PPSSPPSDL\"\n";
    contract(
        "ppsspp",
        toml,
        &Case {
            target: "ppsspp",
            file: "ppsspp.ini",
            relative_path: ".config/ppsspp/PSP/SYSTEM/ppsspp.ini",
            change: (
                key("ppsspp.ini", "Graphics", "InternalResolution"),
                Value::Integer(3),
            ),
            add: (
                key("ppsspp.ini", "Graphics", "EmukeepTest"),
                Value::String("on".into()),
            ),
            remove: key("ppsspp.ini", "Graphics", "FrameSkipType"),
            absent: key("ppsspp.ini", "Graphics", "EmukeepAbsent"),
            running: FakeProcesses {
                names: vec!["PPSSPPSDL"],
                flatpak: vec![],
            },
            idle: FakeProcesses {
                names: vec!["PPSSPP-helper"],
                flatpak: vec![],
            },
        },
    );
}

#[test]
fn primehack_ini_config_meets_the_contract() {
    let toml = "[paths]\n\"Dolphin.ini\" = { path = \"~/.var/app/io.github.shiiion.primehack/config/dolphin-emu/Dolphin.ini\", format = \"ini\" }\n\
                [process]\nflatpak = \"io.github.shiiion.primehack\"\n";
    contract(
        "primehack",
        toml,
        &Case {
            target: "primehack",
            file: "Dolphin.ini",
            relative_path: ".var/app/io.github.shiiion.primehack/config/dolphin-emu/Dolphin.ini",
            change: (
                key("Dolphin.ini", "Core", "GFXBackend"),
                Value::String("OGL".into()),
            ),
            add: (
                key("Dolphin.ini", "Core", "EmukeepTest"),
                Value::String("on".into()),
            ),
            remove: key("Dolphin.ini", "Core", "DPL2Quality"),
            absent: key("Dolphin.ini", "Core", "EmukeepAbsent"),
            running: FakeProcesses {
                names: vec![],
                flatpak: vec!["io.github.shiiion.primehack"],
            },
            idle: FakeProcesses {
                names: vec!["primehack"],
                flatpak: vec!["org.ppsspp.PPSSPP"],
            },
        },
    );
}

#[test]
fn shadps4_json_config_meets_the_contract() {
    let toml = "[paths]\n\"config.json\" = { path = \"~/.local/share/shadPS4/config.json\", format = \"json\" }\n\
                [process]\nname = \"shadps4\"\nflatpak = \"net.shadps4.shadPS4\"\n";
    contract(
        "shadps4",
        toml,
        &Case {
            target: "shadps4",
            file: "config.json",
            relative_path: ".local/share/shadPS4/config.json",
            change: (
                key("config.json", "GPU", "window_width"),
                Value::Integer(1920),
            ),
            add: (
                key("config.json", "GPU", "emukeep_test"),
                Value::Boolean(true),
            ),
            remove: key("config.json", "GPU", "hdr_allowed"),
            absent: key("config.json", "GPU", "emukeep_absent"),
            running: FakeProcesses {
                names: vec!["shadps4"],
                flatpak: vec![],
            },
            idle: FakeProcesses {
                names: vec![],
                flatpak: vec!["org.other.App"],
            },
        },
    );
}
