//! `doctor` under `import` when `switch` has an importer: `nsz` and whether Eden still needs it,
//! Eden's keys, and Eden's external content folder.

mod support;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use support::doctor::{Fixture, ImportKit};
use support::switch::SwitchHome;

fn setup() -> (Fixture, SwitchHome) {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nswitch = \"~/Downloads/switch\"\n",
    );
    let home = SwitchHome::in_home(fixture.home.path());
    std::fs::create_dir_all(home.path("Downloads/switch")).expect("folder");
    (fixture, home)
}

fn examine(fixture: &Fixture, home: &SwitchHome, kit: &ImportKit) -> Report {
    fixture.examine_import_on(&home.registry(), kit)
}

fn named<'a>(report: &'a Report, name: &str) -> &'a Check {
    let Usage::Used(checks) = report.usage(Feature::Import) else {
        panic!("import is not used");
    };
    checks
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {checks:#?}"))
}

fn kit() -> ImportKit {
    ImportKit::importing(&["switch"])
}

#[test]
fn switch_is_no_longer_reported_as_not_supported() {
    let (fixture, home) = setup();

    let report = examine(&fixture, &home, &kit());

    let Usage::Used(checks) = report.usage(Feature::Import) else {
        panic!("used");
    };
    assert!(
        !checks
            .iter()
            .any(|check| check.detail.contains("not supported yet")),
        "{checks:#?}"
    );
    assert_eq!(named(&report, "watch folder: switch").status, Status::Ready);
}

#[test]
fn nsz_that_is_found_is_ready_and_says_where_and_whether_eden_needs_it() {
    let (fixture, home) = setup();

    let report = examine(&fixture, &home, &kit());

    let nsz = named(&report, "nsz");
    assert_eq!(nsz.status, Status::Ready);
    assert!(nsz.detail.contains("/usr/bin/nsz"), "{}", nsz.detail);
    assert!(
        nsz.detail.contains("needed for compressed files"),
        "{}",
        nsz.detail
    );
    assert!(nsz.detail.contains("0.2.1"), "{}", nsz.detail);
    assert!(
        nsz.detail.contains("(Eden does from 0.2.2-rc0)"),
        "the first version that reads them, from Eden's version table: {}",
        nsz.detail
    );
}

#[test]
fn a_missing_nsz_is_a_warning_with_the_fix_and_says_eden_still_needs_it() {
    let (fixture, home) = setup();
    let mut kit = kit();
    kit.nsz = Err("nsz is not on PATH".to_owned());

    let report = examine(&fixture, &home, &kit);

    let nsz = named(&report, "nsz");
    assert_eq!(nsz.status, Status::Warning);
    assert!(nsz.detail.contains("nsz is not on PATH"), "{}", nsz.detail);
    assert!(
        nsz.detail
            .contains("Eden 0.2.1 does not read .nsz or .xcz files as they are"),
        "{}",
        nsz.detail
    );
    let fix = nsz.fix.as_deref().expect("a fix");
    assert!(fix.contains("[import.tools] nsz"), "{fix}");
    assert!(!fix.contains("http"), "no download link: {fix}");
    assert!(matches!(
        report.gate(Feature::Import, Targets::All),
        Gate::Go { .. }
    ));
}

#[test]
fn nsz_is_not_needed_when_eden_reads_compressed_files_and_es_de_lists_them() {
    let (fixture, home) = setup();
    home.eden_version("v0.2.2-rc0");
    home.esde_lists_compressed();
    let mut kit = kit();
    kit.nsz = Err("nsz is not on PATH".to_owned());

    let report = examine(&fixture, &home, &kit);

    let nsz = named(&report, "nsz");
    assert_eq!(nsz.status, Status::Warning);
    assert!(nsz.detail.contains("not needed"), "{}", nsz.detail);
}

#[test]
fn eden_that_reads_them_with_an_es_de_that_does_not_list_them_still_needs_nsz_for_base_games() {
    let (fixture, home) = setup();
    home.eden_version("v0.2.2-rc0");
    let mut kit = kit();
    kit.nsz = Err("nsz is not on PATH".to_owned());

    let report = examine(&fixture, &home, &kit);

    let detail = &named(&report, "nsz").detail;
    assert!(
        detail.contains("ES-DE's switch system does not list"),
        "{detail}"
    );
    assert!(detail.contains("compressed base games"), "{detail}");
}

#[test]
fn edens_keys_are_ready_when_prod_keys_is_there_and_a_warning_when_not() {
    let (fixture, home) = setup();

    let ready = examine(&fixture, &home, &kit());
    std::fs::remove_file(home.path(".local/share/eden/keys/prod.keys")).expect("remove");
    let missing = examine(&fixture, &home, &kit());

    assert_eq!(named(&ready, "Eden keys").status, Status::Ready);
    let warning = named(&missing, "Eden keys");
    assert_eq!(warning.status, Status::Warning);
    assert!(warning.detail.contains("prod.keys"), "{}", warning.detail);
    assert!(warning.fix.is_some());
}

#[test]
fn edens_external_content_folder_is_ready_when_set_and_a_warning_when_not() {
    let (fixture, home) = setup();

    let ready = examine(&fixture, &home, &kit());
    home.content_folders(&[]);
    let none = examine(&fixture, &home, &kit());
    home.content_folders(&[&home.path("not-there")]);
    let gone = examine(&fixture, &home, &kit());

    let folder = named(&ready, "Eden external content folder");
    assert_eq!(folder.status, Status::Ready);
    assert!(folder.detail.contains("eden-content"), "{}", folder.detail);
    let unset = named(&none, "Eden external content folder");
    assert_eq!(unset.status, Status::Warning);
    assert!(
        unset
            .fix
            .as_deref()
            .is_some_and(|fix| fix.contains("Settings \u{2192} General \u{2192} External Content")),
        "{unset:?}"
    );
    assert_eq!(
        named(&gone, "Eden external content folder").status,
        Status::Warning
    );
}

#[test]
fn a_missing_content_folder_or_eden_does_not_stop_import_because_base_games_still_go() {
    let (fixture, home) = setup();
    home.content_folders(&[]);
    let no_folder = examine(&fixture, &home, &kit());
    home.without_eden();
    let no_eden = examine(&fixture, &home, &kit());

    for report in [&no_folder, &no_eden] {
        assert!(matches!(
            report.gate(Feature::Import, Targets::All),
            Gate::Go { .. }
        ));
    }
    assert_eq!(
        named(&no_eden, "Eden external content folder").status,
        Status::Warning
    );
}

#[test]
fn without_eden_the_eden_checks_say_so() {
    let (fixture, home) = setup();
    home.without_eden();

    let report = examine(&fixture, &home, &kit());

    assert!(
        named(&report, "Eden external content folder")
            .detail
            .contains("Eden was not found")
    );
    assert_eq!(named(&report, "Eden keys").status, Status::Warning);
}

#[test]
fn a_watch_table_without_switch_has_no_switch_checks() {
    let (fixture, home) = setup();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nps3 = \"~/Downloads/ps3\"\n",
    );

    let report = examine(&fixture, &home, &ImportKit::importing(&["switch", "ps3"]));

    let Usage::Used(checks) = report.usage(Feature::Import) else {
        panic!("used");
    };
    assert!(
        !checks
            .iter()
            .any(|check| check.name == "nsz" || check.name.starts_with("Eden")),
        "{checks:#?}"
    );
}
