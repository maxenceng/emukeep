//! Which SDL an install reads input through: the copy of libSDL3 it ships, whether that lies in a
//! Flatpak's sandbox, the SDL major version and the hints, from fixture homes.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{Adapter, AzaharAdapter, Host, SdlSource};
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
    adapter.sdl_source(&installs[0])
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
        assert_eq!(adapter.sdl_source(&install), None);
    }
}
