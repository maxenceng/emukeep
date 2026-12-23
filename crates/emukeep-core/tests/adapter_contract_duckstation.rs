//! The DuckStation adapter runs the adapter contract on its AppImage, Flatpak and native fixture
//! homes, and keeps repeated keys as they are.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{Adapter, DuckstationAdapter, Host};
use emukeep_core::intent::{NativeKey, Value};
use support::appimage::StandIn;
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new("settings.ini", Some(section), key)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "duckstation",
        file: "settings.ini",
        relative_path,
        change: (key("GPU", "Multisamples"), Value::Integer(4)),
        add: (key("GPU", "EmukeepTest"), Value::String("on".into())),
        remove: key("GPU", "PGXPEnable"),
        absent: key("GPU", "EmukeepAbsent"),
        running: FakeProcesses {
            names: vec!["bash", "duckstation-qt"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "other-tool"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn an_appimage_meets_the_contract() {
    let mut case = case(".local/share/duckstation/settings.ini");
    // An AppImage's command name is AppRun: it is told by what it runs, which the contract's
    // process lists do not give. A native process name still counts.
    case.running = FakeProcesses {
        names: vec!["duckstation-qt"],
        flatpak: vec![],
    };
    run(
        "duckstation-appimage",
        &case,
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(DuckstationAdapter::with_runtime(
                "duckstation",
                Host::at(home.path()),
                Arc::new(StandIn::new().member(
                    "usr/bin/duckstation-qt",
                    b"\x7fELF\0\x000.1-13119-g77844bb79\x000.1-13119\0",
                )),
            ))
        },
    );
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/org.duckstation.DuckStation/config/duckstation/settings.ini");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["org.duckstation.DuckStation"],
    };
    run(
        "duckstation-flatpak",
        &case,
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(DuckstationAdapter::new(
                "duckstation",
                Host::at(home.path()),
            ))
        },
    );
}

#[test]
fn a_native_install_meets_the_contract() {
    run(
        "duckstation-native",
        &case(".local/share/duckstation/settings.ini"),
        |home| {
            let host = Host {
                path: vec![home.path().join("usr/bin")],
                ..Host::at(home.path())
            };
            Box::new(DuckstationAdapter::new("duckstation", host))
        },
    );
}

/// A process list with names and the executables the processes run.
struct Running {
    names: Vec<&'static str>,
    executables: Vec<&'static str>,
}

impl emukeep_core::adapters::ProcessList for Running {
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
    use emukeep_core::adapters::RunState;
    let home = Home::from_fixture("duckstation-appimage");
    let adapter = DuckstationAdapter::new("duckstation", Host::at(home.path()));

    // The command name is AppRun and the first argument is the AppImage, called anything.
    let running = Running {
        names: vec!["AppRun", "renamed-emulator.AppImage"],
        executables: vec![
            "/usr/bin/bash",
            "/tmp/.mount_renamedAbC123/usr/bin/duckstation-qt",
        ],
    };
    assert_eq!(adapter.is_running(&running), RunState::Running);

    let other_app = Running {
        names: vec!["AppRun", "other.AppImage"],
        executables: vec!["/tmp/.mount_otherXyZ/usr/bin/other-app"],
    };
    assert_eq!(adapter.is_running(&other_app), RunState::NotRunning);
}

#[test]
fn a_system_that_will_not_list_processes_leaves_it_not_known() {
    use emukeep_core::adapters::RunState;
    let home = Home::from_fixture("duckstation-appimage");
    let adapter = DuckstationAdapter::new("duckstation", Host::at(home.path()));

    assert_eq!(
        adapter.is_running(&support::doctor::Unlistable),
        RunState::CannotList
    );
}

#[test]
fn files_with_repeated_keys_open_and_stay_byte_identical() {
    let home = Home::from_fixture("duckstation-native");
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    let adapter = DuckstationAdapter::new("duckstation", host);
    let install = &adapter.installs()[0];

    for (file, key) in [
        ("settings.ini", "OpenPauseMenu = "),
        ("settings.ini", "Cross = "),
        ("inputprofiles/Handheld.ini", "Cross = "),
    ] {
        let open = adapter.open(install, file).expect(file);
        assert_eq!(
            open.original.matches(key).count(),
            2,
            "{file} holds {key}twice"
        );
        assert_eq!(open.codec.render(), open.original, "{file}");
        assert!(!open.changed(), "{file}");
    }
}

#[test]
fn a_native_entry_on_a_repeated_key_is_refused_by_the_codec_and_nothing_is_written() {
    let home = Home::from_fixture("duckstation-native");
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    let adapter = DuckstationAdapter::new("duckstation", host);
    let before = home.read(".local/share/duckstation/settings.ini");

    let refused = support::homes::apply(
        &adapter,
        &[support::homes::set(
            "duckstation",
            &key("Hotkeys", "OpenPauseMenu"),
            Value::String("Keyboard/Escape".into()),
        )],
    );

    assert!(refused.is_err());
    assert_eq!(home.read(".local/share/duckstation/settings.ini"), before);
}

#[test]
fn the_probe_recipe_is_what_the_probe_observed() {
    use emukeep_core::adapters::{CloseMethod, StartMode};
    let home = Home::from_fixture("duckstation-native");

    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    let adapter = DuckstationAdapter::new("duckstation", host);
    let recipe = adapter
        .probe_recipe(&adapter.installs()[0])
        .expect("a recipe");

    // Observed on the 0.1-13119 AppImage, on a scratch config and home under a headless gamescope:
    // SIGTERM to `duckstation-qt` ended it in about 0.1 s (the exit code was not captured), and the
    // main window's geometry was only saved on exit with `NoDesktopFile` set, which keeps
    // DuckStation from asking whether to create a launcher shortcut.
    assert_eq!(recipe.start, StartMode::NestedDisplay);
    assert_eq!(recipe.writes, WriteMoment::OnClose);
    assert_eq!(recipe.close, CloseMethod::Sigterm);
    assert_eq!(
        recipe.seed,
        [
            (key("Main", "SetupWizardIncomplete"), Value::Boolean(false)),
            (key("Main", "NoDesktopFile"), Value::Boolean(true)),
            (key("AutoUpdater", "CheckAtStartup"), Value::Boolean(false)),
        ]
    );
}
