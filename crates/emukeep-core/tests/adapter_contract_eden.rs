//! The Eden adapter runs the adapter contract on its AppImage, Flatpak and native fixture homes,
//! and says how it is probed.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{Adapter, EdenAdapter, Host, ProcessList, RunState};
use emukeep_core::intent::{NativeKey, Value};
use support::appimage::StandIn;
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new("qt-config.ini", Some(section), key)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "eden",
        file: "qt-config.ini",
        relative_path,
        change: (key("Renderer", "resolution_setup"), Value::Integer(3)),
        add: (key("Renderer", "EmukeepTest"), Value::String("on".into())),
        remove: key("Controls", "touchscreen_angle"),
        absent: key("Renderer", "EmukeepAbsent"),
        running: FakeProcesses {
            names: vec!["bash", "eden"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "eden-tool"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn an_appimage_meets_the_contract() {
    let mut case = case(".config/eden/qt-config.ini");
    // An AppImage's command name is AppRun: it is told by what it runs, which the contract's
    // process lists do not give. A native process name still counts.
    case.running = FakeProcesses {
        names: vec!["eden"],
        flatpak: vec![],
    };
    run("eden-appimage", &case, |home: &Home| -> Box<dyn Adapter> {
        Box::new(EdenAdapter::with_runtime(
            "eden",
            Host::at(home.path()),
            Arc::new(StandIn::new().eden_release("v0.2.1")),
        ))
    });
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/dev.eden_emu.eden/config/eden/qt-config.ini");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["dev.eden_emu.eden"],
    };
    run("eden-flatpak", &case, |home: &Home| -> Box<dyn Adapter> {
        Box::new(EdenAdapter::new("eden", Host::at(home.path())))
    });
}

#[test]
fn a_native_install_meets_the_contract() {
    run("eden-native", &case(".config/eden/qt-config.ini"), |home| {
        let host = Host {
            path: vec![home.path().join("usr/bin")],
            ..Host::at(home.path())
        };
        Box::new(EdenAdapter::new("eden", host))
    });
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
    let home = Home::from_fixture("eden-appimage");
    let adapter = EdenAdapter::new("eden", Host::at(home.path()));

    // The command name is AppRun and the first argument is the AppImage, called anything.
    let running = Running {
        names: vec!["AppRun", "renamed-emulator.AppImage"],
        executables: vec!["/usr/bin/bash", "/tmp/.mount_renamedAbC123/usr/bin/eden"],
    };
    assert_eq!(adapter.is_running(&running), RunState::Running);

    let other_app = Running {
        names: vec!["AppRun", "other.AppImage"],
        executables: vec!["/tmp/.mount_otherXyZ/usr/bin/eden-cli"],
    };
    assert_eq!(adapter.is_running(&other_app), RunState::NotRunning);
}

#[test]
fn a_system_that_will_not_list_processes_leaves_it_not_known() {
    let home = Home::from_fixture("eden-appimage");
    let adapter = EdenAdapter::new("eden", Host::at(home.path()));

    assert_eq!(
        adapter.is_running(&support::doctor::Unlistable),
        RunState::CannotList
    );
}

#[test]
fn the_probe_recipe_is_the_nested_display_the_config_folder_the_seed_and_the_keys_link() {
    use emukeep_core::adapters::{CloseMethod, ProbeLink, StartMode};
    // The keys are linked from where the probed install keeps them: the Flatpak's sandbox, or
    // the host's data folder.
    for (fixture, keys, config) in [
        (
            "eden-flatpak",
            ".var/app/dev.eden_emu.eden/data/eden/keys",
            ".var/app/dev.eden_emu.eden/config/eden",
        ),
        ("eden-native", ".local/share/eden/keys", ".config/eden"),
    ] {
        let home = Home::from_fixture(fixture);
        let host = Host {
            path: vec![home.path().join("usr/bin")],
            ..Host::at(home.path())
        };
        let adapter = EdenAdapter::new("eden", host);
        let installs = adapter.installs();
        assert_eq!(installs.len(), 1, "{fixture}");

        let recipe = adapter.probe_recipe(&installs[0]).expect("a recipe");

        assert_eq!(recipe.start, StartMode::NestedDisplay);

        assert_eq!(recipe.writes, WriteMoment::AtStart);
        assert_eq!(recipe.close, CloseMethod::Sigterm);
        assert_eq!(
            recipe.folders,
            [home.path().join(config)],
            "so the migration prompt does not show"
        );
        assert_eq!(
            recipe.seed,
            [(key("UI", "check_for_updates"), Value::Boolean(false))]
        );
        assert_eq!(
            recipe.link,
            [ProbeLink {
                from: home.path().join(keys),
                to: "keys".into(),
                generated: vec!["_autogenerated".to_owned()],
            }],
            "so the missing-keys prompt does not show"
        );
    }
}
