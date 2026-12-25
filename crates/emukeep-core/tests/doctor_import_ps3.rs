//! `doctor` under `import` when `ps3` has an importer: RPCS3 and its version, the drive it installs
//! into, and PS3Dec, which only an RPCS3 that does not boot encrypted disc images needs.

mod support;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use support::doctor::{Fixture, ImportKit};
use support::ps3::Ps3Home;

fn setup() -> (Fixture, Ps3Home) {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nps3 = \"~/Downloads/ps3\"\n",
    );
    let home = Ps3Home::in_home(fixture.home.path());
    std::fs::create_dir_all(home.path("Downloads/ps3")).expect("folder");
    (fixture, home)
}

fn examine(fixture: &Fixture, home: &Ps3Home, kit: &ImportKit) -> Report {
    fixture.examine_import_on(&home.registry(), kit)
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

fn kit() -> ImportKit {
    ImportKit::importing(&["ps3"])
}

#[test]
fn ps3_is_no_longer_reported_as_not_supported_and_its_rom_folder_is_checked() {
    let (fixture, home) = setup();

    let report = examine(&fixture, &home, &kit());

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.detail.contains("not supported yet")),
        "{:#?}",
        checks(&report)
    );
    assert_eq!(
        named(&report, "ES-DE ROM folder: ps3").status,
        Status::Ready
    );
}

#[test]
fn rpcs3_is_ready_with_its_version_and_its_drive() {
    let (fixture, home) = setup();

    let report = examine(&fixture, &home, &kit());

    let rpcs3 = named(&report, "RPCS3");
    assert_eq!(rpcs3.status, Status::Ready, "{rpcs3:?}");
    assert!(rpcs3.detail.contains("0.0.42-19759"), "{rpcs3:?}");
    let drive = named(&report, "RPCS3 dev_hdd0");
    assert_eq!(drive.status, Status::Ready, "{drive:?}");
    assert_eq!(drive.detail, home.path("hdd0").display().to_string() + "/");
}

#[test]
fn an_rpcs3_whose_version_cannot_be_read_is_a_warning() {
    let (fixture, home) = setup();
    home.rpcs3_version("no version here");

    let report = examine(&fixture, &home, &kit());

    let rpcs3 = named(&report, "RPCS3");
    assert_eq!(rpcs3.status, Status::Warning, "{rpcs3:?}");
}

#[test]
fn no_rpcs3_is_a_warning_as_only_ps3_items_wait_without_it() {
    let (fixture, home) = setup();
    home.without_rpcs3();

    let report = examine(&fixture, &home, &kit());

    assert_eq!(named(&report, "RPCS3").status, Status::Warning);
    assert!(
        named(&report, "RPCS3").detail.contains("PS3 items wait"),
        "{:?}",
        named(&report, "RPCS3")
    );
    assert!(matches!(
        report.gate(Feature::Import, Targets::All),
        Gate::Go { .. }
    ));
}

#[test]
fn a_drive_that_is_not_there_is_a_warning() {
    let (fixture, home) = setup();
    std::fs::remove_dir_all(home.path("hdd0")).expect("remove");

    let report = examine(&fixture, &home, &kit());

    assert_eq!(named(&report, "RPCS3 dev_hdd0").status, Status::Warning);
}

#[test]
fn ps3dec_is_not_needed_by_an_rpcs3_that_boots_encrypted_images_even_when_missing() {
    let (fixture, home) = setup();
    let mut kit = kit();
    kit.ps3dec = Err("PS3Dec is not on PATH".to_owned());

    let report = examine(&fixture, &home, &kit);

    let ps3dec = named(&report, "PS3Dec");
    assert_eq!(ps3dec.status, Status::Ready);
    assert!(ps3dec.detail.starts_with("not needed"), "{ps3dec:?}");
}

#[test]
fn ps3dec_missing_where_rpcs3_needs_it_is_a_warning_and_found_is_ready() {
    let (fixture, home) = setup();
    home.rpcs3_version("RPCS3 0.0.40-19000-abcdef12 Alpha");
    let mut without = kit();
    without.ps3dec = Err("PS3Dec is not on PATH".to_owned());

    let missing = examine(&fixture, &home, &without);
    let found = examine(&fixture, &home, &kit());

    let missing = named(&missing, "PS3Dec");
    assert_eq!(missing.status, Status::Warning, "{missing:?}");
    assert!(missing.detail.contains("0.0.40-19000"), "{missing:?}");
    let found = named(&found, "PS3Dec");
    assert_eq!(found.status, Status::Ready, "{found:?}");
    assert!(found.detail.contains("/usr/bin/PS3Dec"), "{found:?}");
}
