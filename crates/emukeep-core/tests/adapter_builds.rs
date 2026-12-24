//! Each full adapter reads a build that is not an install of the user's: an AppImage, an unpacked
//! folder or a Flatpak app folder, with its version read the way an install's is.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use emukeep_core::adapters::{
    Adapter, AdapterError, AzaharAdapter, BuildRun, CemuAdapter, DolphinAdapter,
    DuckstationAdapter, EdenAdapter, Host, InstallKind, Pcsx2Adapter, RetroArchAdapter,
    RyubingAdapter,
};
use support::appimage::StandIn;

fn scratch() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

/// An executable file, as an AppImage is.
fn executable(path: &Path, bytes: &[u8]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, bytes).expect("write");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
    path.to_owned()
}

/// A Flatpak app folder: `metadata` and `files/`, with the metainfo of `app_id` listing `version`.
fn flatpak_app(dir: &Path, app_id: &str, version: &str) -> PathBuf {
    let app = dir.join("app");
    fs::create_dir_all(app.join("files/share/metainfo")).expect("create dirs");
    fs::write(
        app.join("metadata"),
        format!(
            "[Application]\nname={app_id}\nruntime=org.kde.Platform/x86_64/6.9\ncommand=azahar\n"
        ),
    )
    .expect("write metadata");
    fs::write(
        app.join(format!("files/share/metainfo/{app_id}.metainfo.xml")),
        format!(
            "<component><releases><release version=\"{version}\" date=\"2026-12-06\" /></releases></component>"
        ),
    )
    .expect("write metainfo");
    app
}

fn host(dir: &Path) -> Host {
    Host::at(dir)
}

#[test]
fn an_eden_appimage_is_read_with_the_version_its_metainfo_lists() {
    let dir = scratch();
    let image = executable(&dir.path().join("eden.AppImage"), b"#!");
    let adapter = EdenAdapter::with_runtime(
        "eden",
        host(dir.path()),
        Arc::new(StandIn::new().eden_release("v0.2.1")),
    );

    let build = adapter.read_build(&image).expect("a build");

    assert_eq!(build.kind, InstallKind::AppImage);
    assert_eq!(build.run, BuildRun::Program(image));
    assert_eq!(
        build.version,
        adapter.version_scheme().and_then(|s| s.parse("0.2.1"))
    );
}

#[test]
fn a_flatpak_app_folder_is_read_with_its_app_id_and_the_version_of_its_metainfo() {
    let dir = scratch();
    let app = flatpak_app(dir.path(), "org.azahar_emu.Azahar", "2127.1");
    let adapter = AzaharAdapter::new("azahar", host(dir.path()));

    let build = adapter.read_build(&app).expect("a build");

    assert_eq!(build.kind, InstallKind::Flatpak);
    assert_eq!(
        build.run,
        BuildRun::Flatpak {
            app_id: "org.azahar_emu.Azahar".into(),
            // The sandbox mounts what --app-path names on /app: the app's `files`.
            app_path: app.join("files"),
            command: "azahar".into(),
            // The runtime its metadata names, which `--runtime-version` may have to follow.
            runtime: Some("org.kde.Platform/x86_64/6.9".into()),
        }
    );
    assert_eq!(
        build.version,
        adapter.version_scheme().and_then(|s| s.parse("2127.1"))
    );
}

#[test]
fn an_unpacked_ryubing_folder_is_a_tarball_whose_executable_names_its_version() {
    let dir = scratch();
    let executable = executable(
        &dir.path().join("publish/Ryujinx"),
        &support::ryubing::binary("1.4.15+5716537"),
    );
    let adapter = RyubingAdapter::new("ryubing", host(dir.path()));

    let build = adapter
        .read_build(&dir.path().join("publish"))
        .expect("a build");

    assert_eq!(build.kind, InstallKind::Tarball);
    assert_eq!(build.run, BuildRun::Program(executable));
    assert_eq!(
        build.version,
        adapter.version_scheme().and_then(|s| s.parse("1.4.15"))
    );
}

#[test]
fn a_folder_with_the_executable_under_bin_is_a_native_build_read_by_its_prefix_metainfo() {
    let dir = scratch();
    let prefix = dir.path().join("dolphin");
    executable(&prefix.join("bin/dolphin-emu"), b"\x7fELF");
    fs::create_dir_all(prefix.join("share/metainfo")).expect("create dirs");
    fs::write(
        prefix.join("share/metainfo/org.DolphinEmu.dolphin-emu.metainfo.xml"),
        "<component><releases><release version=\"2509\" date=\"2026-09-01\" /></releases></component>",
    )
    .expect("write metainfo");
    let adapter = DolphinAdapter::new("dolphin", host(dir.path()));

    let build = adapter.read_build(&prefix).expect("a build");

    assert_eq!(build.kind, InstallKind::Native);
    assert_eq!(build.run, BuildRun::Program(prefix.join("bin/dolphin-emu")));
    assert_eq!(
        build.version,
        adapter.version_scheme().and_then(|s| s.parse("2509"))
    );
}

#[test]
fn a_pcsx2_appimage_and_a_duckstation_appimage_and_a_cemu_one_are_read() {
    let dir = scratch();
    let image = executable(&dir.path().join("x.AppImage"), b"#!");

    let pcsx2 = Pcsx2Adapter::with_runtime(
        "pcsx2",
        host(dir.path()),
        Arc::new(StandIn::new().release("v2.9.219")),
    );
    let build = pcsx2.read_build(&image).expect("a build");
    assert_eq!(
        build.version,
        pcsx2.version_scheme().and_then(|s| s.parse("v2.9.219"))
    );

    let cemu = CemuAdapter::with_runtime("cemu", host(dir.path()), Arc::new(StandIn::new()));
    let build = cemu.read_build(&image).expect("a build");
    assert_eq!(build.kind, InstallKind::AppImage);
    assert_eq!(build.version, None, "no version text in this image");

    let duck =
        DuckstationAdapter::with_runtime("duckstation", host(dir.path()), Arc::new(StandIn::new()));
    assert_eq!(duck.read_build(&image).expect("a build").version, None);
}

#[test]
fn a_retroarch_flatpak_app_folder_is_read() {
    let dir = scratch();
    let app = flatpak_app(dir.path(), "org.libretro.RetroArch", "1.21.0");
    let adapter = RetroArchAdapter::new("retroarch", host(dir.path()));

    let build = adapter.read_build(&app).expect("a build");

    assert_eq!(build.kind, InstallKind::Flatpak);
    assert_eq!(
        build.version,
        adapter.version_scheme().and_then(|s| s.parse("1.21.0"))
    );
}

#[test]
fn a_path_that_is_no_build_is_refused_naming_the_path() {
    let dir = scratch();
    let adapter = EdenAdapter::new("eden", host(dir.path()));
    fs::create_dir_all(dir.path().join("empty")).expect("create dir");
    fs::write(dir.path().join("notes.txt"), "x").expect("write");

    for path in [
        dir.path().join("missing"),
        dir.path().join("empty"),
        dir.path().join("notes.txt"),
    ] {
        match adapter.read_build(&path) {
            Err(AdapterError::Io { path: named, .. }) => assert_eq!(named, path),
            other => panic!("{}: {other:?}", path.display()),
        }
    }
}

#[test]
fn dolphin_ships_no_appimage_so_one_is_refused() {
    let dir = scratch();
    let image = executable(&dir.path().join("dolphin.AppImage"), b"#!");
    let adapter = DolphinAdapter::new("dolphin", host(dir.path()));

    assert!(adapter.read_build(&image).is_err());
}

#[test]
fn another_apps_flatpak_folder_is_refused_naming_both_apps() {
    let dir = scratch();
    let app = flatpak_app(dir.path(), "org.azahar_emu.Azahar", "2127.1");
    let adapter = EdenAdapter::new("eden", host(dir.path()));

    match adapter.read_build(&app) {
        Err(AdapterError::Io { message, .. }) => {
            assert!(message.contains("org.azahar_emu.Azahar"), "{message}");
            assert!(message.contains("dev.eden_emu.eden"), "{message}");
        }
        other => panic!("{other:?}"),
    }
}
