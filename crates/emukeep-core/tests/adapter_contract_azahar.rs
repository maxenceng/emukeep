//! The Azahar adapter runs the adapter contract on its AppImage, Flatpak and native fixture homes,
//! and says how it is probed.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{
    Adapter, AzaharAdapter, CloseMethod, Host, ProcessList, RunState, StartMode,
};
use emukeep_core::intent::{NativeKey, Value};
use support::appimage::StandIn;
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new("qt-config.ini", Some(section), key)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "azahar",
        file: "qt-config.ini",
        relative_path,
        change: (key("Renderer", "resolution_factor"), Value::Integer(2)),
        add: (key("Renderer", "EmukeepTest"), Value::String("on".into())),
        remove: key("Controls", "profiles\\size"),
        absent: key("Renderer", "EmukeepAbsent"),
        running: FakeProcesses {
            names: vec!["bash", "azahar"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "azahar-room"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn an_appimage_meets_the_contract() {
    let mut case = case(".config/azahar-emu/qt-config.ini");
    // An AppImage's command name is `AppRun.wrapped`: it is told by what it runs, which the
    // contract's process lists do not give. A native process name still counts.
    case.running = FakeProcesses {
        names: vec!["azahar"],
        flatpak: vec![],
    };
    run(
        "azahar-appimage",
        &case,
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(AzaharAdapter::with_runtime(
                "azahar",
                Host::at(home.path()),
                Arc::new(StandIn::new().azahar_release("2127.1.1")),
            ))
        },
    );
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/org.azahar_emu.Azahar/config/azahar-emu/qt-config.ini");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["org.azahar_emu.Azahar"],
    };
    run("azahar-flatpak", &case, |home: &Home| -> Box<dyn Adapter> {
        Box::new(AzaharAdapter::new("azahar", Host::at(home.path())))
    });
}

#[test]
fn a_native_install_meets_the_contract() {
    run(
        "azahar-native",
        &case(".config/azahar-emu/qt-config.ini"),
        |home| {
            let host = Host {
                path: vec![home.path().join("usr/bin")],
                ..Host::at(home.path())
            };
            Box::new(AzaharAdapter::new("azahar", host))
        },
    );
}

/// The executables of the processes that run, and their names.
struct Running {
    names: Vec<&'static str>,
    executables: Vec<&'static str>,
}

impl ProcessList for Running {
    fn process_names(&self) -> std::io::Result<Vec<String>> {
        Ok(self.names.iter().map(|n| (*n).to_owned()).collect())
    }

    fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn executables(&self) -> std::io::Result<Vec<std::path::PathBuf>> {
        Ok(self.executables.iter().map(Into::into).collect())
    }
}

#[test]
fn an_appimage_is_running_by_the_executable_in_its_mount_whatever_the_image_is_called() {
    let home = Home::from_fixture("azahar-appimage");
    let adapter = AzaharAdapter::new("azahar", Host::at(home.path()));

    // As observed: the executable is `usr/bin/azahar` under a mount named after the image, the
    // command name is `AppRun.wrapped`, and the AppImage's runtime is a second process.
    for mount in ["azahar", "renamed-emulator", "Azahar-2127.1.1-x86_64"] {
        let running = Running {
            names: vec!["AppRun.wrapped", "azahar.AppImage"],
            executables: vec![
                "/usr/bin/bash",
                "/path/to/Applications/azahar.AppImage",
                match mount {
                    "azahar" => "/tmp/.mount_azaharAbC123/usr/bin/azahar",
                    "renamed-emulator" => "/tmp/.mount_renameXyZ789/usr/bin/azahar",
                    _ => "/tmp/.mount_Azahar0dEf45/usr/bin/azahar",
                },
            ],
        };
        assert_eq!(adapter.is_running(&running), RunState::Running, "{mount}");
    }

    let only_the_runtime = Running {
        names: vec!["azahar.AppImage-other", "AppRun.wrapped"],
        executables: vec!["/tmp/.mount_otherXyZ/usr/bin/azahar-room"],
    };
    assert_eq!(adapter.is_running(&only_the_runtime), RunState::NotRunning);
}

#[test]
fn a_system_that_will_not_list_processes_leaves_it_not_known() {
    let home = Home::from_fixture("azahar-appimage");
    let adapter = AzaharAdapter::new("azahar", Host::at(home.path()));

    assert_eq!(
        adapter.is_running(&support::doctor::Unlistable),
        RunState::CannotList
    );
}

#[test]
fn the_probe_recipe_is_the_nested_display_the_close_message_the_seeds_and_the_data_folder() {
    for (fixture, data) in [
        (
            "azahar-flatpak",
            ".var/app/org.azahar_emu.Azahar/data/azahar-emu",
        ),
        ("azahar-native", ".local/share/azahar-emu"),
    ] {
        let home = Home::from_fixture(fixture);
        let data = home.path().join(data);
        let host = Host {
            path: vec![home.path().join("usr/bin")],
            ..Host::at(home.path())
        };
        let adapter = AzaharAdapter::new("azahar", host);
        let installs = adapter.installs();
        assert_eq!(installs.len(), 1, "{fixture}");

        let recipe = adapter.probe_recipe(&installs[0]).expect("a recipe");

        assert_eq!(recipe.start, StartMode::NestedDisplay);

        assert_eq!(recipe.writes, WriteMoment::AtStart);
        assert_eq!(recipe.close, CloseMethod::WmDeleteWindow);
        assert_eq!(
            recipe.seed,
            [
                (
                    key("Miscellaneous", "check_for_update_on_start"),
                    Value::Boolean(false)
                ),
                (
                    key("Data%20Storage", "use_custom_storage"),
                    Value::Boolean(false)
                ),
            ],
            "so no update check starts and a copied config never opens the real NAND or SD card"
        );
        assert_eq!(
            recipe.folders,
            [data],
            "so the Citra and Lime3DS migration prompt does not show"
        );
        assert!(recipe.link.is_empty());
    }
}
