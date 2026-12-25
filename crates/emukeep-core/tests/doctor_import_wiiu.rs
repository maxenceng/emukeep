//! `doctor` under `import` when `wiiu` has an importer: Cemu's MLC and game path, and whether
//! ES-DE's `wiiu` system lists `.wiiu`. Each is a warning: without one, only what needs it fails,
//! and the import of images and of every other system goes on.

mod support;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use support::doctor::{Fixture, ImportKit};
use support::wiiu::WiiuHome;

fn setup() -> (Fixture, WiiuHome) {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nwiiu = \"~/Downloads/wiiu\"\n",
    );
    let home = WiiuHome::in_home(fixture.home.path());
    std::fs::create_dir_all(home.path("Downloads/wiiu")).expect("folder");
    (fixture, home)
}

fn examine(fixture: &Fixture, home: &WiiuHome) -> Report {
    fixture.examine_import_on(&home.registry(), &ImportKit::importing(&["wiiu"]))
}

fn checks(report: &Report) -> &[Check] {
    let Usage::Used(checks) = report.usage(Feature::Import) else {
        panic!("import is not used");
    };
    checks
}

fn named<'a>(report: &'a Report, name: &str) -> &'a Check {
    checks(report)
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", checks(report)))
}

fn goes(report: &Report) -> bool {
    matches!(report.gate(Feature::Import, Targets::All), Gate::Go { .. })
}

#[test]
fn a_machine_that_is_ready_has_every_wiiu_check_ready_and_no_not_supported_line() {
    let (fixture, home) = setup();

    let report = examine(&fixture, &home);

    for name in [
        "Cemu MLC",
        "Cemu game path",
        "ES-DE extension: .wiiu",
        "ES-DE ROM folder: wiiu",
    ] {
        let check = named(&report, name);
        assert_eq!(check.status, Status::Ready, "{check:?}");
    }
    assert!(
        named(&report, "Cemu MLC")
            .detail
            .contains(&home.path("mlc01").display().to_string())
    );
    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.detail.contains("not supported yet")),
        "{:#?}",
        checks(&report)
    );
    assert!(goes(&report));
}

#[test]
fn an_mlc_that_cannot_be_found_or_written_is_a_warning_that_says_images_still_import() {
    let (fixture, home) = setup();
    std::fs::remove_dir(home.path("mlc01")).expect("remove");

    let report = examine(&fixture, &home);

    let check = named(&report, "Cemu MLC");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("was not found"), "{check:?}");
    assert!(
        check.detail.contains("image files still import"),
        "{check:?}"
    );
    assert!(goes(&report), "the import of every other item goes on");
}

#[test]
fn an_mlc_that_is_not_writable_is_a_warning() {
    let (fixture, home) = setup();
    emukeep_testkit::close_folder(&home.path("mlc01"));
    // A superuser writes anywhere: the check cannot fail there.
    if rustix::process::geteuid().is_root() {
        return;
    }

    let report = examine(&fixture, &home);

    let check = named(&report, "Cemu MLC");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("not writable"), "{check:?}");
    emukeep_testkit::reopen_folder(&home.path("mlc01"));
}

#[test]
fn no_cemu_or_settings_that_cannot_be_read_warns_on_the_mlc_and_the_game_path_with_the_reason() {
    let (fixture, home) = setup();
    home.without_cemu();

    let report = examine(&fixture, &home);

    for name in ["Cemu MLC", "Cemu game path"] {
        let check = named(&report, name);
        assert_eq!(check.status, Status::Warning, "{check:?}");
        assert!(check.detail.contains("Cemu was not found"), "{check:?}");
    }
    assert!(goes(&report));

    let (fixture, home) = setup();
    home.write(
        ".config/Cemu/settings.xml",
        "<content><mlc_path>/x</content>",
    );
    let report = examine(&fixture, &home);
    assert!(
        named(&report, "Cemu MLC")
            .detail
            .contains("settings cannot be read")
    );
}

#[test]
fn a_default_mlc_that_cemu_has_not_made_yet_is_a_warning_naming_the_folder() {
    let (fixture, home) = setup();
    home.cemu_settings(None, &["wiiu-games"]);

    let report = examine(&fixture, &home);

    let check = named(&report, "Cemu MLC");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(
        check
            .detail
            .contains(&home.path(".local/share/Cemu/mlc01").display().to_string()),
        "{check:?}"
    );
}

#[test]
fn a_cemu_with_no_game_path_is_a_warning_saying_nus_dumps_fail() {
    let (fixture, home) = setup();
    home.cemu_settings(Some("mlc01"), &[]);

    let report = examine(&fixture, &home);

    let check = named(&report, "Cemu game path");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("lists no game path"), "{check:?}");
    assert!(check.detail.contains("NUS dumps"), "{check:?}");
    assert_eq!(named(&report, "Cemu MLC").status, Status::Ready);
    assert!(goes(&report));
}

#[test]
fn a_game_path_that_is_missing_is_a_warning() {
    let (fixture, home) = setup();
    std::fs::remove_dir(home.path("wiiu-games")).expect("remove");

    let report = examine(&fixture, &home);

    let check = named(&report, "Cemu game path");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("was not found"), "{check:?}");
}

#[test]
fn a_wiiu_system_that_does_not_list_wiiu_is_a_warning_naming_the_custom_system_file() {
    let (fixture, home) = setup();
    home.without_the_custom_system();

    let report = examine(&fixture, &home);

    let check = named(&report, "ES-DE extension: .wiiu");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("does not list .wiiu"), "{check:?}");
    assert!(
        check.detail.contains("custom_systems/es_systems.xml"),
        "{check:?}"
    );
    assert!(
        check
            .detail
            .contains("updates, DLC and images still import"),
        "{check:?}"
    );
    assert!(goes(&report));
}

#[test]
fn a_wiiu_system_with_no_title_id_command_is_a_warning_naming_the_command() {
    let (fixture, home) = setup();
    home.without_the_title_id_command();

    let report = examine(&fixture, &home);

    let check = named(&report, "ES-DE extension: .wiiu");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(
        check.detail.contains("\"Cemu title id (emukeep)\""),
        "{check:?}"
    );
    assert!(goes(&report));
}

#[test]
fn without_es_de_the_extension_check_is_a_warning_with_the_reason() {
    let (fixture, home) = setup();
    std::fs::remove_dir_all(home.path("ES-DE")).expect("remove");

    let report = examine(&fixture, &home);

    let check = named(&report, "ES-DE extension: .wiiu");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("ES-DE was not found"), "{check:?}");
}

#[test]
fn nothing_wiiu_is_checked_when_wiiu_is_not_watched() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nswitch = \"~/Downloads/switch\"\n",
    );
    let home = WiiuHome::in_home(fixture.home.path());
    std::fs::create_dir_all(home.path("Downloads/switch")).expect("folder");

    let report =
        fixture.examine_import_on(&home.registry(), &ImportKit::importing(&["switch", "wiiu"]));

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("Cemu")),
        "{:#?}",
        checks(&report)
    );
}
