//! The Cemu adapter runs the adapter contract on its AppImage, Flatpak and native fixture homes,
//! and says how it is probed.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{
    Adapter, CemuAdapter, CloseMethod, Host, ProcessList, RunState, StartMode,
};
use emukeep_core::intent::{NativeKey, Value};
use support::appimage::StandIn;
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new("settings.xml", Some(section), key)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "cemu",
        file: "settings.xml",
        relative_path,
        change: (key("content", "check_update"), Value::Boolean(false)),
        add: (key("content", "EmukeepTest"), Value::String("on".into())),
        remove: key("content", "fullscreen"),
        absent: key("content", "EmukeepAbsent"),
        running: FakeProcesses {
            names: vec!["bash", "Cemu"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "Cemu-tool"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn an_appimage_meets_the_contract() {
    run(
        "cemu-appimage",
        &case(".config/Cemu/settings.xml"),
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(CemuAdapter::with_runtime(
                "cemu",
                Host::at(home.path()),
                Arc::new(StandIn::new().member("usr/bin/Cemu", b"\0Cemu 2.6\0")),
            ))
        },
    );
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/info.cemu.Cemu/config/Cemu/settings.xml");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["info.cemu.Cemu"],
    };
    run("cemu-flatpak", &case, |home: &Home| -> Box<dyn Adapter> {
        Box::new(CemuAdapter::new("cemu", Host::at(home.path())))
    });
}

#[test]
fn a_native_install_meets_the_contract() {
    run("cemu-native", &case(".config/Cemu/settings.xml"), |home| {
        let host = Host {
            path: vec![home.path().join("usr/bin")],
            ..Host::at(home.path())
        };
        Box::new(CemuAdapter::new("cemu", host))
    });
}

#[test]
fn the_controller_profiles_and_the_games_profile_are_files_of_the_install() {
    for fixture in ["cemu-appimage", "cemu-flatpak", "cemu-native"] {
        let home = Home::from_fixture(fixture);
        let host = Host {
            path: vec![home.path().join("usr/bin")],
            ..Host::at(home.path())
        };
        let adapter = CemuAdapter::with_runtime("cemu", host, Arc::new(StandIn::new()));
        let install = &adapter.installs()[0];

        let files: Vec<_> = install.files.keys().map(String::as_str).collect();
        assert_eq!(
            files,
            ["controllerProfiles/controller0.xml", "settings.xml"],
            "{fixture}"
        );
        let pad = adapter
            .open(install, "controllerProfiles/controller0.xml")
            .expect("open");
        assert_eq!(
            pad.codec
                .get(&NativeKey::new(
                    "controllerProfiles/controller0.xml",
                    Some("emulated_controller/controller/mappings/entry/1"),
                    "button"
                ))
                .expect("read"),
            Some(Value::Integer(0)),
            "{fixture}"
        );
        let game = adapter
            .open_game(install, "00050000101c9500", "gameProfile.ini")
            .expect("open the game's profile");
        assert_eq!(game.original, game.codec.render(), "{fixture}");
        assert!(game.original.contains("accurateShaderMul"), "{fixture}");
    }
}

/// A process list with names and the executables the processes run.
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
fn a_renamed_appimage_is_running_by_the_executable_its_process_runs() {
    let home = Home::from_fixture("cemu-appimage");
    let adapter = CemuAdapter::new("cemu", Host::at(home.path()));

    let running = Running {
        names: vec!["AppRun", "renamed-emulator.AppImage"],
        executables: vec!["/usr/bin/bash", "/tmp/.mount_renamedAbC123/usr/bin/Cemu"],
    };
    assert_eq!(adapter.is_running(&running), RunState::Running);

    let other_app = Running {
        names: vec!["AppRun", "other.AppImage"],
        executables: vec!["/tmp/.mount_otherXyZ/usr/bin/Cemu-cli"],
    };
    assert_eq!(adapter.is_running(&other_app), RunState::NotRunning);
}

#[test]
fn a_native_install_started_as_cemu_in_lower_case_is_running() {
    let home = Home::from_fixture("cemu-native");
    let adapter = CemuAdapter::new("cemu", Host::at(home.path()));

    for running in [
        Running {
            names: vec!["cemu"],
            executables: vec![],
        },
        Running {
            names: vec!["wrapper"],
            executables: vec!["/usr/bin/cemu"],
        },
    ] {
        assert_eq!(adapter.is_running(&running), RunState::Running);
    }
}

#[test]
fn a_system_that_will_not_list_processes_leaves_it_not_known() {
    struct Unlistable;
    impl ProcessList for Unlistable {
        fn process_names(&self) -> std::io::Result<Vec<String>> {
            Err(std::io::Error::other("no /proc"))
        }
        fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
            Err(std::io::Error::other("no flatpak"))
        }
        fn executables(&self) -> std::io::Result<Vec<std::path::PathBuf>> {
            Err(std::io::Error::other("no /proc"))
        }
    }
    let home = Home::from_fixture("cemu-appimage");
    let adapter = CemuAdapter::new("cemu", Host::at(home.path()));

    assert_eq!(adapter.is_running(&Unlistable), RunState::CannotList);
}

#[test]
fn the_probe_starts_in_a_nested_display_closes_the_window_and_seeds_a_scratch_mlc() {
    let home = Home::from_fixture("cemu-appimage");
    let adapter = CemuAdapter::new("cemu", Host::at(home.path()));
    let install = &adapter.installs()[0];

    let recipe = adapter.probe_recipe(install).expect("a recipe");

    assert_eq!(recipe.start, StartMode::NestedDisplay);

    assert_eq!(recipe.writes, WriteMoment::OnClose);
    assert_eq!(recipe.close, CloseMethod::WmDeleteWindow);
    assert_eq!(
        recipe.seed,
        vec![
            (key("content", "check_update"), Value::Boolean(false)),
            (key("content", "mlc_path"), Value::String(String::new())),
        ]
    );
    assert!(recipe.link.is_empty());
    assert!(!recipe.create_config_folder);
}
