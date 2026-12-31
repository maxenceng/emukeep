//! Which SDL an install reads input through: the copy of libSDL3 it ships, whether that lies in a
//! Flatpak's sandbox, the SDL major version and the hints, from fixture homes.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{
    Adapter, AzaharAdapter, CemuAdapter, DolphinAdapter, DuckstationAdapter, EdenAdapter, Host,
    Pcsx2Adapter, RetroArchAdapter, SdlSource,
};
use support::homes::Home;
use support::ryubing::{build, plain};

fn touch(path: &Path) -> PathBuf {
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, b"\x7fELF not a library").expect("write a file");
    path.to_owned()
}

fn source(adapter: &dyn Adapter) -> Option<SdlSource> {
    let installs = adapter.installs();
    assert_eq!(installs.len(), 1, "one install");
    adapter
        .sdl_source(&installs[0])
        .expect("the shipped tables")
}

fn flatpak_files(home: &Home, app: &str) -> PathBuf {
    home.path()
        .join(".local/share/flatpak/app")
        .join(app)
        .join("current/active/files")
}

#[test]
fn a_tarball_that_ships_libsdl3_names_it_with_the_hints_of_its_version() {
    let home = Home::from_fixture("ryubing-tarball");
    let lib = touch(&home.path().join("Applications/publish/libSDL3.so"));

    let source = source(&plain(&home)).expect("an SDL source");

    assert_eq!(source.major, 3);
    assert_eq!(source.bundled, [lib]);
    assert_eq!(source.sandbox, None);
    assert_eq!(
        source.hints,
        [
            ("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned()),
            (
                "SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS".to_owned(),
                "0".to_owned()
            ),
        ]
    );
}

#[test]
fn a_tarball_without_libsdl3_names_no_copy() {
    let home = Home::from_fixture("ryubing-tarball");

    let source = source(&plain(&home)).expect("an SDL source");

    assert!(source.bundled.is_empty());
}

#[test]
fn only_libsdl3_itself_is_a_copy_not_a_library_named_after_it() {
    let home = Home::from_fixture("ryubing-tarball");
    let publish = home.path().join("Applications/publish");
    touch(&publish.join("libSDL3_image.so"));
    touch(&publish.join("libSDL2-2.0.so.0"));
    let versioned = touch(&publish.join("libSDL3.so.0.4.22"));
    let plain_name = touch(&publish.join("libSDL3.so"));

    let source = source(&plain(&home)).expect("an SDL source");

    assert_eq!(source.bundled, [plain_name, versioned]);
}

#[test]
fn ryubing_1_3_3_reads_input_through_sdl2() {
    let home = Home::from_fixture("ryubing-tarball");
    build(&home, "1.3.3+abcdef0");

    let source = source(&plain(&home)).expect("an SDL source");

    assert_eq!(source.major, 2);
}

#[test]
fn a_flatpaks_copy_is_named_by_its_host_path_and_by_the_path_in_its_sandbox() {
    let home = Home::from_fixture("ryubing-flatpak");
    let files = flatpak_files(&home, "io.github.ryubing.Ryujinx");
    let lib = touch(&files.join("lib/libSDL3.so.0"));

    let source = source(&plain(&home)).expect("an SDL source");

    assert_eq!(source.bundled, [lib]);
    let sandbox = source.sandbox.expect("a sandbox");
    assert_eq!(sandbox.app_id, "io.github.ryubing.Ryujinx");
    assert_eq!(sandbox.libraries, [PathBuf::from("/app/lib/libSDL3.so.0")]);
}

#[test]
fn a_flatpak_that_ships_no_libsdl3_has_nothing_to_enumerate_inside() {
    let home = Home::from_fixture("ryubing-flatpak");

    let source = source(&plain(&home)).expect("an SDL source");

    assert!(source.bundled.is_empty());
    assert_eq!(source.sandbox, None);
}

#[test]
fn an_appimage_is_not_opened_so_it_names_no_copy() {
    let home = Home::from_fixture("ryubing-appimage");
    let (adapter, _runtime) = support::ryubing::appimage(
        &home,
        support::appimage::StandIn::new().ryubing_release("1.4.15+5716537"),
    );

    let source = source(&adapter).expect("an SDL source");

    assert_eq!(source.major, 3);
    assert!(source.bundled.is_empty());
    assert_eq!(source.sandbox, None);
}

#[test]
fn azahar_reads_input_through_sdl2_and_ships_no_libsdl3() {
    let home = Home::from_fixture("azahar-flatpak");
    touch(&flatpak_files(&home, "org.azahar_emu.Azahar").join("lib/libSDL2-2.0.so.0"));
    let adapter = AzaharAdapter::new(
        "azahar",
        Host {
            flatpak_system: None,
            ..Host::at(home.path())
        },
    );

    let source = source(&adapter).expect("an SDL source");

    assert_eq!(source.major, 2);
    assert!(source.bundled.is_empty());
    assert_eq!(source.sandbox, None);
}

#[test]
fn a_target_that_reads_no_input_has_no_sdl_source() {
    let home = Home::from_fixture("emudeck");
    let adapter = emukeep_core::adapters::EmuDeckAdapter::new("emudeck", Host::at(home.path()));

    for install in adapter.installs() {
        assert_eq!(adapter.sdl_source(&install), Ok(None));
    }
}

/// A fixture home's Flatpak of `target`, and the adapter that finds it alone.
fn flatpak_adapter(target: &str, home: &Home) -> Box<dyn Adapter> {
    let host = Host {
        flatpak_system: None,
        ..Host::at(home.path())
    };
    match target {
        "cemu" => Box::new(CemuAdapter::new(target, host)),
        "dolphin" => Box::new(DolphinAdapter::new(target, host)),
        "duckstation" => Box::new(DuckstationAdapter::new(target, host)),
        "eden" => Box::new(EdenAdapter::new(target, host)),
        "pcsx2" => Box::new(Pcsx2Adapter::new(target, host)),
        other => panic!("no adapter for {other}"),
    }
}

fn hint(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

/// Each emulator's Flatpak, at the version its fixture lists: the SDL it reads, its hints, and the
/// copy of libSDL3 in its `/app`, which is enumerated inside its sandbox.
#[test]
fn every_emulator_flatpak_names_its_sdl_its_hints_and_the_copy_it_ships() {
    let cases = [
        // Cemu 2.6, the last release, reads SDL2.
        (
            "cemu",
            "info.cemu.Cemu",
            2,
            hint("SDL_JOYSTICK_HIDAPI_PS4", "1"),
            8,
        ),
        // Dolphin 2609b reads SDL3 and combines the Joy-Cons by default.
        (
            "dolphin",
            "org.DolphinEmu.dolphin-emu",
            3,
            hint("SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS", "1"),
            3,
        ),
        // DuckStation 0.1-12640 reads SDL3 with the Xbox HIDAPI driver on.
        (
            "duckstation",
            "org.duckstation.DuckStation",
            3,
            hint("SDL_JOYSTICK_HIDAPI_WII", "1"),
            3,
        ),
        // Eden v0.2.1 reads SDL2 and leaves the Joy-Cons to its own driver.
        (
            "eden",
            "dev.eden_emu.eden",
            2,
            hint("SDL_JOYSTICK_HIDAPI_JOY_CONS", "0"),
            3,
        ),
        // PCSX2 v2.9.219 reads SDL3.
        (
            "pcsx2",
            "net.pcsx2.PCSX2",
            3,
            hint("SDL_JOYSTICK_HIDAPI_WII", "1"),
            2,
        ),
    ];
    for (target, app_id, major, first_hint, hints) in cases {
        let home = Home::from_fixture(&format!("{target}-flatpak"));
        let lib = touch(&flatpak_files(&home, app_id).join("lib/libSDL3.so.0"));

        let source = source(flatpak_adapter(target, &home).as_ref())
            .unwrap_or_else(|| panic!("{target} has an SDL source"));

        assert_eq!(source.major, major, "{target}");
        assert_eq!(source.hints.first(), Some(&first_hint), "{target}");
        assert_eq!(source.hints.len(), hints, "{target}");
        assert_eq!(source.bundled, [lib], "{target}");
        let sandbox = source.sandbox.expect("a sandbox");
        assert_eq!(sandbox.app_id, app_id, "{target}");
        assert_eq!(sandbox.libraries, [PathBuf::from("/app/lib/libSDL3.so.0")]);
    }
}

#[test]
fn every_emulator_flatpak_that_ships_no_libsdl3_has_nothing_to_enumerate_inside() {
    for target in ["cemu", "dolphin", "duckstation", "eden", "pcsx2"] {
        let home = Home::from_fixture(&format!("{target}-flatpak"));

        let source = source(flatpak_adapter(target, &home).as_ref())
            .unwrap_or_else(|| panic!("{target} has an SDL source"));

        assert!(source.bundled.is_empty(), "{target}");
        assert_eq!(source.sandbox, None, "{target}");
    }
}

/// RetroArch's Flatpak fixture, with `line` added to its `retroarch.cfg` when there is one.
fn retroarch_with(line: Option<&str>) -> (Home, RetroArchAdapter) {
    let home = Home::from_fixture("retroarch-flatpak");
    let cfg = home
        .path()
        .join(".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg");
    if let Some(line) = line {
        let mut text = fs::read_to_string(&cfg).expect("read the config");
        text.push_str(line);
        text.push('\n');
        fs::write(&cfg, text).expect("write the config");
    }
    let adapter = RetroArchAdapter::new(
        "retroarch",
        Host {
            flatpak_system: None,
            ..Host::at(home.path())
        },
    );
    (home, adapter)
}

#[test]
fn retroarch_reads_the_sdl_its_joypad_driver_names() {
    let (_home, sdl2) = retroarch_with(Some("input_joypad_driver = \"sdl2\""));
    let (_home3, sdl3) = retroarch_with(Some("input_joypad_driver = \"sdl3\""));

    assert_eq!(source(&sdl2).map(|source| source.major), Some(2));
    assert_eq!(source(&sdl3).map(|source| source.major), Some(3));
}

#[test]
fn retroarch_on_udev_or_naming_no_driver_reads_no_input_through_sdl() {
    let (_home, udev) = retroarch_with(Some("input_joypad_driver = \"udev\""));
    let (_home2, unset) = retroarch_with(None);

    assert_eq!(source(&udev), None);
    assert_eq!(source(&unset), None);
}

#[test]
fn retroarch_whose_config_cannot_be_read_is_taken_to_read_sdl2_and_still_checked() {
    let (home, adapter) = retroarch_with(None);
    let cfg = home
        .path()
        .join(".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg");
    fs::remove_file(&cfg).expect("remove the config");
    fs::create_dir(&cfg).expect("a dir where the config was");

    assert_eq!(source(&adapter).map(|source| source.major), Some(2));
}
