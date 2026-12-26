//! How each emulator's install is started: an AppImage run directly, `flatpak run <app id>`, or
//! the binary on `PATH`; a generic target starts the command its intent names. Fixture homes
//! only: the files are empty and nothing is started.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host, Install, InstallKind, StartCommand};
use emukeep_core::intent;
use emukeep_core::intent::Target;

mod support;
use support::appimage::StandIn;

/// The emulators with an AppImage, the Flatpak app id and the binaries each is installed as.
const EMULATORS: [(&str, &str, &str, &[&str]); 8] = [
    ("cemu", "cemu", "info.cemu.Cemu", &["Cemu"]),
    ("eden", "eden", "dev.eden_emu.eden", &["eden"]),
    ("azahar", "azahar", "org.azahar_emu.Azahar", &["azahar"]),
    ("pcsx2", "pcsx2", "net.pcsx2.PCSX2", &["pcsx2-qt"]),
    (
        "duckstation",
        "duckstation",
        "org.duckstation.DuckStation",
        &["duckstation-qt"],
    ),
    (
        "retroarch",
        "retroarch",
        "org.libretro.RetroArch",
        &["retroarch"],
    ),
    (
        "ryubing",
        "ryujinx",
        "io.github.ryubing.Ryujinx",
        &["Ryujinx"],
    ),
    (
        "dolphin",
        "dolphin",
        "org.DolphinEmu.dolphin-emu",
        &["dolphin-emu"],
    ),
];

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, "").expect("write a file");
}

fn installs(home: &Path, name: &str, path: Vec<std::path::PathBuf>) -> Vec<Install> {
    let host = Host {
        path,
        ..Host::at(home)
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(StandIn::unrunnable()));
    let intent_dir = tempfile::tempdir().expect("temp dir");
    touch(&intent_dir.path().join(format!("emulators/{name}.toml")));
    let loaded = intent::load(intent_dir.path(), &registry).expect("the intent loads");
    registry
        .adapter(name, &loaded.targets()[name])
        .expect("an adapter")
        .installs()
}

fn started(installs: &[Install], kind: InstallKind) -> Option<StartCommand> {
    installs
        .iter()
        .find(|install| install.kind == kind)
        .and_then(|install| install.start.clone())
}

#[test]
fn an_appimage_is_started_by_its_own_path_and_never_extracted_to_run() {
    for (name, prefix, _, _) in EMULATORS {
        if name == "dolphin" {
            continue;
        }
        let home = tempfile::tempdir().expect("temp dir");
        let image = home
            .path()
            .join(format!("Applications/{prefix}-1.AppImage"));
        touch(&image);

        let found = installs(home.path(), name, Vec::new());

        assert_eq!(
            started(&found, InstallKind::AppImage),
            Some(StartCommand::program(&image)),
            "{name}"
        );
    }
}

#[test]
fn a_flatpak_is_started_through_flatpak_run_with_its_app_id() {
    for (name, _, app_id, _) in EMULATORS {
        let home = tempfile::tempdir().expect("temp dir");
        fs::create_dir_all(home.path().join(format!(
            ".local/share/flatpak/app/{app_id}/current/active/files"
        )))
        .expect("create a deployment");

        let found = installs(home.path(), name, Vec::new());

        assert!(
            matches!(
                started(&found, InstallKind::Flatpak),
                Some(StartCommand::Flatpak { app_id: ref id, .. }) if id == app_id
            ),
            "{name}"
        );
    }
}

#[test]
fn a_native_install_is_started_by_the_binary_found_on_path() {
    for (name, _, _, binaries) in EMULATORS {
        let home = tempfile::tempdir().expect("temp dir");
        let bin = home.path().join("usr/bin");
        let binary = bin.join(binaries[0]);
        touch(&binary);

        let found = installs(home.path(), name, vec![bin]);

        assert_eq!(
            started(&found, InstallKind::Native),
            Some(StartCommand::program(&binary)),
            "{name}"
        );
    }
}

#[test]
fn ryubings_unpacked_tarball_is_started_by_its_executable() {
    let home = tempfile::tempdir().expect("temp dir");
    let executable = home.path().join("Applications/publish/Ryujinx");
    touch(&executable);

    let found = installs(home.path(), "ryubing", Vec::new());

    assert_eq!(
        started(&found, InstallKind::Tarball),
        Some(StartCommand::program(&executable))
    );
}

fn generic(toml: &str) -> Target {
    let intent_dir = tempfile::tempdir().expect("temp dir");
    let file = intent_dir.path().join("emulators/rpcs3.toml");
    fs::create_dir_all(file.parent().expect("a parent")).expect("create emulators/");
    fs::write(&file, toml).expect("write the emulator file");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));
    let loaded = intent::load(intent_dir.path(), &registry).expect("the intent loads");
    loaded.targets()["rpcs3"].clone()
}

#[test]
fn a_generic_target_starts_the_command_its_intent_names_with_the_home_expanded() {
    let target = generic(
        "start = [\"~/Applications/rpcs3.AppImage\", \"--no-gui\"]\n[paths]\n\"c.yml\" = { path = \"~/c.yml\", format = \"yaml\" }\n",
    );
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));

    let found = registry
        .adapter("rpcs3", &target)
        .expect("an adapter")
        .installs();

    assert_eq!(
        found[0].start,
        Some(StartCommand::Program {
            program: "/path/to/home/Applications/rpcs3.AppImage".into(),
            args: vec!["--no-gui".to_owned()],
        })
    );
}

#[test]
fn a_generic_target_that_names_no_command_has_nothing_to_start() {
    let target = generic("[paths]\n\"c.yml\" = { path = \"~/c.yml\", format = \"yaml\" }\n");
    let registry = AdapterRegistry::new(Path::new("/path/to/home"));

    let found = registry
        .adapter("rpcs3", &target)
        .expect("an adapter")
        .installs();

    assert_eq!(found[0].start, None);
}

#[test]
fn a_declared_command_beside_a_found_appimage_is_the_declared_install_it_starts() {
    let home = tempfile::tempdir().expect("temp home");
    let image = home.path().join("Applications/rpcs3.AppImage");
    fs::create_dir_all(image.parent().expect("a parent")).expect("dirs");
    fs::write(&image, "").expect("the AppImage stand-in");
    let target = generic("start = [\"~/portable/rpcs3\"]\n");
    let registry = AdapterRegistry::new(home.path());

    let found = registry
        .adapter("rpcs3", &target)
        .expect("an adapter")
        .installs();

    assert_eq!(found[0].kind, InstallKind::Declared);
    assert_eq!(
        found[0].start,
        Some(StartCommand::Program {
            program: home.path().join("portable/rpcs3"),
            args: Vec::new(),
        })
    );
}

#[test]
fn only_cemu_and_azahar_have_no_controller_quit_hotkey_and_need_the_quit_combo() {
    let home = tempfile::tempdir().expect("temp dir");
    let mut needing = Vec::new();
    for (name, ..) in EMULATORS {
        let registry = AdapterRegistry::new(home.path());
        let intent_dir = tempfile::tempdir().expect("temp dir");
        touch(&intent_dir.path().join(format!("emulators/{name}.toml")));
        let loaded = intent::load(intent_dir.path(), &registry).expect("the intent loads");
        let adapter = registry
            .adapter(name, &loaded.targets()[name])
            .expect("an adapter");
        if !adapter.has_quit_hotkey() {
            needing.push(name);
        }
    }

    assert_eq!(needing, ["cemu", "azahar"]);
}
