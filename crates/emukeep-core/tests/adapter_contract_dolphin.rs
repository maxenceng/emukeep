//! The Dolphin adapter runs the adapter contract on its Flatpak and native fixture homes.

mod support;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{Adapter, DolphinAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;

fn key(file: &str, section: &str, key: &str) -> NativeKey {
    NativeKey::new(file, Some(section), key)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "dolphin",
        file: "GFX.ini",
        relative_path,
        change: (
            key("GFX.ini", "Settings", "InternalResolution"),
            Value::Integer(5),
        ),
        add: (
            key("GFX.ini", "Settings", "EmukeepTest"),
            Value::String("on".into()),
        ),
        remove: key("GFX.ini", "Settings", "ShowFPS"),
        absent: key("GFX.ini", "Settings", "EmukeepAbsent"),
        running: FakeProcesses {
            names: vec!["bash", "dolphin-emu"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "dolphin-tool"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu/GFX.ini");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["org.DolphinEmu.dolphin-emu"],
    };
    run(
        "dolphin-flatpak",
        &case,
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(DolphinAdapter::new("dolphin", Host::at(home.path())))
        },
    );
}

#[test]
fn a_native_install_meets_the_contract() {
    run(
        "dolphin-native",
        &case(".config/dolphin-emu/GFX.ini"),
        |home| {
            let host = Host {
                path: vec![home.path().join("usr/bin")],
                ..Host::at(home.path())
            };
            Box::new(DolphinAdapter::new("dolphin", host))
        },
    );
}

fn flatpak_adapter(home: &Home) -> DolphinAdapter {
    DolphinAdapter::new("dolphin", Host::at(home.path()))
}

#[test]
fn the_pad_configs_and_controller_profiles_open_as_plain_ini() {
    let home = Home::from_fixture("dolphin-flatpak");
    let adapter = flatpak_adapter(&home);
    let install = &adapter.installs()[0];

    for (file, section, name) in [
        ("GCPadNew.ini", "GCPad1", "Device"),
        ("WiimoteNew.ini", "Wiimote1", "Device"),
        (
            "Config/Profiles/GCPad/GC_xbox_layout.ini",
            "Profile",
            "Device",
        ),
        (
            "Config/Profiles/Wiimote/Wii_classic_controller.ini",
            "Profile",
            "Device",
        ),
    ] {
        let open = adapter.open(install, file).expect(file);
        let held = open.codec.get(&key(file, section, name)).expect(file);
        assert!(matches!(held, Some(Value::String(_))), "{file}: {held:?}");
        assert!(!open.changed(), "{file}");
    }
}

#[test]
fn the_no_gui_build_and_the_flatpak_app_each_mean_dolphin_runs() {
    use emukeep_core::adapters::RunState;
    let home = Home::from_fixture("dolphin-flatpak");
    let adapter = flatpak_adapter(&home);
    let processes =
        |names: Vec<&'static str>, flatpak: Vec<&'static str>| FakeProcesses { names, flatpak };

    // Linux cuts a command name at 15 bytes: `dolphin-emu-nogui` is listed as `dolphin-emu-nog`.
    assert_eq!(
        adapter.is_running(&processes(vec!["dolphin-emu-nog"], vec![])),
        RunState::Running
    );
    assert_eq!(
        adapter.is_running(&processes(vec![], vec!["org.DolphinEmu.dolphin-emu"])),
        RunState::Running
    );
    assert_eq!(
        adapter.is_running(&support::doctor::Unlistable),
        RunState::CannotList
    );
}

#[test]
fn the_probe_recipe_is_what_the_probe_observed() {
    use emukeep_core::adapters::{CloseMethod, StartMode};
    let home = Home::from_fixture("dolphin-flatpak");

    let adapter = flatpak_adapter(&home);
    let recipe = adapter
        .probe_recipe(&adapter.installs()[0])
        .expect("a recipe");

    // The Flatpak has no `dolphin-emu-nogui`: the Qt build runs in a nested display and
    // SIGTERM makes it save its config and exit.
    assert_eq!(recipe.start, StartMode::NestedDisplay);
    assert_eq!(recipe.writes, WriteMoment::OnClose);
    assert_eq!(recipe.close, CloseMethod::Sigterm);
    assert_eq!(
        recipe.seed,
        [
            (
                key("Dolphin.ini", "Analytics", "PermissionAsked"),
                Value::Boolean(true)
            ),
            (
                key("Dolphin.ini", "Analytics", "Enabled"),
                Value::Boolean(false)
            ),
        ]
    );
}
