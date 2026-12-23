//! The RetroArch adapter runs the adapter contract on its AppImage, Flatpak and native fixture
//! homes, and says how it is probed.

mod support;

use emukeep_core::adapters::WriteMoment;
use emukeep_core::adapters::{Adapter, CloseMethod, ProcessList, RunState, StartMode};
use emukeep_core::intent::{NativeKey, Value};
use support::appimage::StandIn;
use support::contract::{Case, FakeProcesses, run};
use support::homes::Home;
use support::retroarch::{appimage, flatpak, native};

fn key(name: &str) -> NativeKey {
    NativeKey::new("retroarch.cfg", None, name)
}

fn case(relative_path: &'static str) -> Case {
    Case {
        target: "retroarch",
        file: "retroarch.cfg",
        relative_path,
        change: (key("video_driver"), Value::String("gl".into())),
        add: (key("emukeep_test"), Value::String("on".into())),
        remove: key("audio_driver"),
        absent: key("emukeep_absent"),
        running: FakeProcesses {
            names: vec!["bash", "retroarch"],
            flatpak: vec![],
        },
        idle: FakeProcesses {
            names: vec!["bash", "retroarch-cli-tool"],
            flatpak: vec!["org.other.App"],
        },
    }
}

#[test]
fn an_appimage_meets_the_contract() {
    let mut case = case(".config/retroarch/retroarch.cfg");
    // An AppImage's command name is not the binary's: it is told by what it runs, which the
    // contract's process lists do not give. A native process name still counts.
    case.running = FakeProcesses {
        names: vec!["retroarch"],
        flatpak: vec![],
    };
    run(
        "retroarch-appimage",
        &case,
        |home: &Home| -> Box<dyn Adapter> {
            Box::new(appimage(home, StandIn::new().retroarch_release("1.22.2")).0)
        },
    );
}

#[test]
fn the_flatpak_meets_the_contract() {
    let mut case = case(".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg");
    case.running = FakeProcesses {
        names: vec![],
        flatpak: vec!["org.libretro.RetroArch"],
    };
    run(
        "retroarch-flatpak",
        &case,
        |home: &Home| -> Box<dyn Adapter> { Box::new(flatpak(home)) },
    );
}

#[test]
fn a_native_install_meets_the_contract() {
    run(
        "retroarch-native",
        &case(".config/retroarch/retroarch.cfg"),
        |home| Box::new(native(home)),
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
    let home = Home::from_fixture("retroarch-appimage");
    let (adapter, _) = appimage(&home, StandIn::new());

    for mount in ["retroarch", "renamed-frontend", "RetroArch-1.22.2-x86_64"] {
        let running = Running {
            names: vec!["AppRun.wrapped", "retroarch.AppImage"],
            executables: vec![
                "/usr/bin/bash",
                match mount {
                    "retroarch" => "/tmp/.mount_retroarch/usr/bin/retroarch",
                    "renamed-frontend" => "/tmp/.mount_renamed-frontend/usr/bin/retroarch",
                    _ => "/tmp/.mount_RetroArch-1.22.2-x86_64/usr/bin/retroarch",
                },
            ],
        };
        assert_eq!(adapter.is_running(&running), RunState::Running, "{mount}");
    }

    let idle = Running {
        names: vec!["AppRun.wrapped", "retroarch.AppImage"],
        executables: vec!["/tmp/.mount_other/usr/bin/other", "/usr/bin/retroarch-tool"],
    };
    assert_eq!(adapter.is_running(&idle), RunState::NotRunning);
}

#[test]
fn the_probe_turns_video_and_audio_off_saves_on_exit_and_closes_on_sigterm() {
    let home = Home::from_fixture("retroarch-native");
    let adapter = native(&home);
    let recipe = adapter
        .probe_recipe(&adapter.installs()[0])
        .expect("a recipe");

    assert_eq!(recipe.start, StartMode::NoDisplay);

    assert_eq!(recipe.writes, WriteMoment::OnClose);
    assert_eq!(recipe.close, CloseMethod::Sigterm);
    assert_eq!(
        recipe.seed,
        [
            (key("video_driver"), Value::String("null".into())),
            (key("audio_driver"), Value::String("null".into())),
            (key("config_save_on_exit"), Value::Boolean(true)),
            (key("desktop_menu_enable"), Value::Boolean(false)),
            (key("history_list_enable"), Value::Boolean(false)),
            (key("log_to_file"), Value::Boolean(false)),
        ]
    );
    assert!(!recipe.create_config_folder && !recipe.create_data_folder);
    assert!(recipe.link.is_empty());
}
