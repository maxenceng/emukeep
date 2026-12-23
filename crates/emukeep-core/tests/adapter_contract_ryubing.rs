//! The Ryubing adapter runs the adapter contract on its tarball, AppImage, Flatpak and native
//! fixture homes, and says how it is probed and when it runs.

mod support;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{Adapter, CloseMethod, ProcessList, RunState, StartMode, Unsupported};
use emukeep_core::intent::NativeKey;
use emukeep_core::intent::Value;
use support::appimage::StandIn;
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;
use support::ryubing::{appimage, native, plain};

fn key(name: &str) -> NativeKey {
    NativeKey::new("Config.json", None, name)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "ryubing",
        file: "Config.json",
        relative_path,
        change: (key("res_scale"), Value::Integer(3)),
        add: (key("emukeep_test"), Value::Boolean(true)),
        remove: key("audio_volume"),
        absent: key("emukeep_absent"),
        running: FakeProcesses {
            names: vec!["bash", "Ryujinx"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "Ryujinx-tool"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn the_tarball_meets_the_contract() {
    run(
        "ryubing-tarball",
        &case(".config/Ryujinx/Config.json"),
        |home: &Home| Box::new(plain(home)),
    );
}

#[test]
fn an_appimage_meets_the_contract() {
    let mut case = case(".config/Ryujinx/Config.json");
    // An AppImage's command name is not the binary's: it is told by what it runs.
    case.running = FakeProcesses {
        names: vec!["Ryujinx"],
        flatpak: vec![],
    };
    run(
        "ryubing-appimage",
        &case,
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(appimage(home, StandIn::new().ryubing_release("1.4.0+a2b8127")).0)
        },
    );
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/io.github.ryubing.Ryujinx/config/Ryujinx/Config.json");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["io.github.ryubing.Ryujinx"],
    };
    run(
        "ryubing-flatpak",
        &case,
        |home: &Home| -> Box<dyn Adapter> { Box::new(plain(home)) },
    );
}

#[test]
fn a_native_install_meets_the_contract() {
    let mut case = case(".config/Ryujinx/Config.json");
    case.running = FakeProcesses {
        names: vec!["ryujinx"],
        flatpak: vec![],
    };
    run("ryubing-native", &case, |home: &Home| -> Box<dyn Adapter> {
        Box::new(native(home))
    });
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
    let home = Home::from_fixture("ryubing-appimage");
    let (adapter, _) = appimage(&home, StandIn::new());

    for mount in ["Ryujinx", "renamed-frontend", "Ryujinx-1.4.15-x64"] {
        let running = Running {
            names: vec!["AppRun.wrapped", "Ryujinx.AppImage"],
            executables: vec![
                "/usr/bin/bash",
                match mount {
                    "Ryujinx" => "/tmp/.mount_Ryujinx/usr/lib/Ryujinx",
                    "renamed-frontend" => "/tmp/.mount_renamed-frontend/usr/lib/Ryujinx",
                    _ => "/tmp/.mount_Ryujinx-1.4.15-x64/usr/lib/Ryujinx",
                },
            ],
        };
        assert_eq!(adapter.is_running(&running), RunState::Running, "{mount}");
    }

    let idle = Running {
        names: vec!["AppRun.wrapped", "Ryujinx.AppImage"],
        executables: vec!["/tmp/.mount_other/usr/bin/other", "/usr/bin/Ryujinx-tool"],
    };
    assert_eq!(adapter.is_running(&idle), RunState::NotRunning);
}

#[test]
fn a_build_is_probed_without_a_display_started_headless_and_closed_by_sigterm() {
    for fixture in ["ryubing-tarball", "ryubing-native"] {
        let home = Home::from_fixture(fixture);
        let adapter = native(&home);
        let recipe = adapter
            .probe_recipe(&adapter.installs()[0])
            .expect("a recipe");

        assert_eq!(recipe.start, StartMode::NoDisplay, "{fixture}");

        assert_eq!(recipe.writes, WriteMoment::AtStartWhenMigrating);
        assert_eq!(recipe.close, CloseMethod::Sigterm, "{fixture}");
        assert_eq!(
            recipe.args,
            ["--no-gui", "--list-input-ids", "emukeep-probe"],
            "{fixture}"
        );
        assert_eq!(
            recipe.env,
            [("SDL_VIDEO_DRIVER".to_owned(), "dummy".to_owned())],
            "{fixture}"
        );
        assert!(recipe.seed.is_empty(), "{fixture}");
        assert!(!recipe.create_config_folder && !recipe.create_data_folder);
        assert!(recipe.link.is_empty());
    }
}

#[test]
fn an_appimage_is_probed_the_same_way() {
    let home = Home::from_fixture("ryubing-appimage");
    let (adapter, _) = appimage(&home, StandIn::new().ryubing_release("1.4.0+a2b8127"));

    let recipe = adapter
        .probe_recipe(&adapter.installs()[0])
        .expect("a recipe");

    assert_eq!(recipe.args[0], "--no-gui");
    assert_eq!(recipe.start, StartMode::NoDisplay);
}

#[test]
fn the_flatpak_is_not_probed_and_says_why() {
    let home = Home::from_fixture("ryubing-flatpak");
    let adapter = plain(&home);

    let err: Unsupported = adapter
        .probe_recipe(&adapter.installs()[0])
        .expect_err("unsupported");

    assert!(err.what.contains("Flatpak"), "{err}");
    assert!(err.what.contains("wrapper"), "{err}");
}

#[test]
fn an_install_that_is_gone_is_not_probed() {
    let home = Home::from_fixture("ryubing-native");
    let adapter = native(&home);
    let install = adapter.installs()[0].clone();
    std::fs::remove_file(home.path().join("usr/bin/ryujinx")).expect("remove");

    assert!(adapter.probe_recipe(&install).is_err());
}
