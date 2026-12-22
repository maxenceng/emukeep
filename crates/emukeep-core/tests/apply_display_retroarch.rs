//! `apply` of a display profile on RetroArch's native fixture home: the resolution option of the
//! three cores that give a size, the aspect of `retroarch.cfg`, and a warning for a core whose
//! option is not translated.

mod support;

use emukeep_core::apply::Status;
use emukeep_core::intent::Aspect;
use support::apply::{Flags, machine, registry, run_displayed};
use support::display::Wanted;
use support::doctor::Fixture;
use support::retroarch::CONFIG;

fn retroarch() -> Fixture {
    let fixture = machine("retroarch-native", "retroarch", "");
    fixture.intent_file("emukeep.toml", "[profile.tv]\n[profile.default]\n");
    fixture
}

fn read(fixture: &Fixture, relative: &str) -> String {
    fixture.home.read(&format!("{CONFIG}/{relative}"))
}

fn applied(fixture: &Fixture, wanted: &Wanted) -> emukeep_core::apply::Report {
    run_displayed(
        fixture,
        &registry(fixture),
        &[],
        Flags::default(),
        Some(&wanted.matched()),
    )
}

#[test]
fn each_core_gets_the_smallest_size_it_offers_that_reaches_the_target() {
    let fixture = retroarch();

    let report = applied(&fixture, &Wanted::nothing().height(1440));

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    // 1440 / 240 is 6: Beetle offers 8x. Flycast's 4:3 list has 1920x1440.
    assert!(
        read(&fixture, "config/Beetle PSX HW/Beetle PSX HW.opt")
            .contains("beetle_psx_hw_internal_resolution = \"8x\"\n")
    );
    assert!(
        read(&fixture, "config/Flycast/Flycast.opt")
            .contains("reicast_internal_resolution = \"1920x1440\"\n")
    );
    let mupen = read(&fixture, "config/Mupen64Plus-Next/Mupen64Plus-Next.opt");
    assert!(
        mupen.contains("mupen64plus-43screensize = \"1920x1440\"\n"),
        "{mupen}"
    );
    assert!(
        mupen.contains("mupen64plus-169screensize = \"2560x1440\"\n"),
        "{mupen}"
    );
}

#[test]
fn one_pixel_over_a_size_takes_the_next_one() {
    let fixture = retroarch();

    applied(&fixture, &Wanted::nothing().height(1441));

    assert!(
        read(&fixture, "config/Flycast/Flycast.opt")
            .contains("reicast_internal_resolution = \"2560x1920\"\n")
    );
}

#[test]
fn a_core_with_an_option_that_is_not_translated_is_named_in_a_warning() {
    let fixture = retroarch();

    let report = applied(&fixture, &Wanted::nothing().height(1080));

    let warnings = &report.targets[0].warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("dolphin_emu") && w.contains("not translated")),
        "{warnings:?}"
    );
    assert!(
        read(&fixture, "config/dolphin_emu/dolphin_emu.opt")
            == read(&retroarch(), "config/dolphin_emu/dolphin_emu.opt"),
        "its options file is not touched"
    );
}

#[test]
fn the_aspect_is_the_cores_own_or_the_whole_output() {
    // The fixture holds the core's own (22) already.
    for (aspect, index, status) in [
        (Aspect::Native, "22", Status::Unchanged),
        (Aspect::Display, "24", Status::Written),
    ] {
        let fixture = retroarch();

        let report = applied(&fixture, &Wanted::nothing().aspect(aspect));

        assert_eq!(report.targets[0].status, status, "{report:?}");
        assert!(
            read(&fixture, "retroarch.cfg")
                .contains(&format!("aspect_ratio_index = \"{index}\"\n")),
            "{aspect:?}"
        );
    }
}

#[test]
fn a_target_past_every_size_a_core_offers_writes_the_largest_and_says_so() {
    let fixture = retroarch();

    let report = applied(&fixture, &Wanted::nothing().height(5000));

    assert!(
        read(&fixture, "config/Beetle PSX HW/Beetle PSX HW.opt")
            .contains("beetle_psx_hw_internal_resolution = \"16x\"\n")
    );
    assert!(
        report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("Beetle PSX HW") && w.contains("5000p")),
        "{:?}",
        report.targets[0].warnings
    );
}

#[test]
fn a_flycast_that_already_names_its_options_flycast_gets_that_name() {
    let fixture = retroarch();
    let path = fixture
        .home
        .path()
        .join(CONFIG)
        .join("config/Flycast/Flycast.opt");
    std::fs::write(&path, "flycast_internal_resolution = \"640x480\"\n").expect("write");

    applied(&fixture, &Wanted::nothing().height(960));

    assert_eq!(
        read(&fixture, "config/Flycast/Flycast.opt"),
        "flycast_internal_resolution = \"1280x960\"\n"
    );
}

#[test]
fn a_flycast_options_file_that_names_no_option_gets_the_old_name_and_a_warning_says_so() {
    let fixture = retroarch();
    let path = fixture
        .home
        .path()
        .join(CONFIG)
        .join("config/Flycast/Flycast.opt");
    std::fs::write(&path, "").expect("write");

    let report = applied(&fixture, &Wanted::nothing().height(960));

    assert_eq!(
        read(&fixture, "config/Flycast/Flycast.opt"),
        "reicast_internal_resolution = \"1280x960\"\n"
    );
    let warnings = &report.targets[0].warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Flycast.opt names no option")),
        "{warnings:?}"
    );
    // A file that already holds the old names says which, and nothing is guessed.
    let named = retroarch();
    let report = applied(&named, &Wanted::nothing().height(960));
    assert!(
        !report.targets[0]
            .warnings
            .iter()
            .any(|w| w.contains("names no option")),
        "{:?}",
        report.targets[0].warnings
    );
}
