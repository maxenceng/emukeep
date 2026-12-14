//! The EmuDeck adapter runs the adapter contract on both of its files.

mod support;

use emukeep_core::adapters::{Adapter, EmuDeckAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;

fn case(file: &'static str, change: (NativeKey, Value), add: NativeKey, remove: NativeKey) -> Case {
    Case {
        target: "emudeck",
        file,
        relative_path: if file == "settings.json" {
            ".config/EmuDeck/settings.json"
        } else {
            ".config/EmuDeck/settings.sh"
        },
        change,
        add: (add, Value::String("on".into())),
        remove,
        absent: NativeKey::new(file, Some("automap"), "emukeep_absent"),
        running: FakeProcesses {
            names: vec!["bash", "emudeck"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "es-de"],
            flatpak: vec![],
        },
    }
}

fn adapter(home: &Home) -> Box<dyn Adapter> {
    Box::new(EmuDeckAdapter::new("emudeck", Host::at(home.path())))
}

#[test]
fn settings_json_meets_the_contract() {
    let json = |key| NativeKey::new("settings.json", Some("automap"), key);
    let case = case(
        "settings.json",
        (json("dolphin"), Value::Boolean(true)),
        json("emukeep_test"),
        json("dolphin"),
    );

    run("emudeck", &case, adapter);
}

#[test]
fn settings_sh_meets_the_contract() {
    let sh = |key| NativeKey::new("settings.sh", None, key);
    let mut case = case(
        "settings.sh",
        (sh("autoMapDolphin"), Value::Boolean(true)),
        sh("emukeepTest"),
        sh("autoMapCemu"),
    );
    case.absent = sh("emukeepAbsent");

    run("emudeck", &case, adapter);
}
