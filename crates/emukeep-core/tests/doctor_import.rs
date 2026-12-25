//! `doctor` under `import`: each watch folder there or makeable, ES-DE's ROM folders of the watched
//! systems writable, `7z` and `notify-send` found, and the systems nothing imports yet.

mod support;

use std::fs;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use emukeep_testkit::{close_folder, reopen_folder};
use support::doctor::{Fixture, ImportKit};

fn with_esde(fixture: &Fixture) {
    let home = fixture.home.path();
    let settings = home.join("ES-DE/settings/es_settings.xml");
    fs::create_dir_all(settings.parent().expect("a parent")).expect("settings dir");
    fs::write(
        settings,
        format!(
            "<?xml version=\"1.0\"?>\n<string name=\"MediaDirectory\" value=\"{0}/media\" />\n<string name=\"ROMDirectory\" value=\"{0}/roms\" />\n",
            home.display()
        ),
    )
    .expect("settings");
    for system in ["switch", "ps3"] {
        fs::create_dir_all(home.join("roms").join(system)).expect("roms");
    }
}

fn checks(report: &Report) -> &[Check] {
    match report.usage(Feature::Import) {
        Usage::Used(checks) => checks,
        other => panic!("import is {other:?}"),
    }
}

fn named<'a>(report: &'a Report, name: &str) -> &'a Check {
    checks(report)
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", checks(report)))
}

fn watching(fixture: &Fixture) {
    fixture.intent_file("emukeep.toml", "[import.watch]\nswitch = \"~/Downloads/switch\"\nps3 = \"~/Downloads/ps3\"\nps4 = \"~/Downloads/ps4\"\n");
}

#[test]
fn an_intent_with_no_watch_table_and_no_folder_does_not_use_import() {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");

    let report = fixture.examine_import(&ImportKit::default());

    assert_eq!(*report.usage(Feature::Import), Usage::NotUsed);
}

#[test]
fn a_default_watch_folder_that_exists_makes_import_used() {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");
    fs::create_dir_all(fixture.home.path().join("Downloads/switch")).expect("folder");

    let report = fixture.examine_import(&ImportKit::default());

    assert!(matches!(report.usage(Feature::Import), Usage::Used(_)));
}

#[test]
fn each_watched_folder_with_an_importer_is_ready_when_there_or_makeable() {
    let fixture = Fixture::new();
    watching(&fixture);
    with_esde(&fixture);
    fs::create_dir_all(fixture.home.path().join("Downloads/switch")).expect("folder");
    let kit = ImportKit::importing(&["switch", "ps3"]);

    let report = fixture.examine_import(&kit);

    let switch = named(&report, "watch folder: switch");
    assert_eq!(switch.status, Status::Ready);
    assert!(
        switch.detail.contains("Downloads/switch"),
        "{}",
        switch.detail
    );
    let ps3 = named(&report, "watch folder: ps3");
    assert_eq!(ps3.status, Status::Ready);
    assert!(ps3.detail.contains("will be created"), "{}", ps3.detail);
}

#[test]
fn a_watch_folder_that_cannot_be_written_or_made_is_missing_and_named() {
    let fixture = Fixture::new();
    watching(&fixture);
    with_esde(&fixture);
    let folder = fixture.home.path().join("Downloads/switch");
    fs::create_dir_all(&folder).expect("folder");
    close_folder(&folder);
    let closed = fixture.home.path().join("Downloads");
    // ps3's folder would have to be made inside a folder that is closed.
    close_folder(&closed);

    let report = fixture.examine_import(&ImportKit::importing(&["switch", "ps3"]));
    reopen_folder(&closed);
    reopen_folder(&folder);

    let switch = named(&report, "watch folder: switch");
    assert_eq!(switch.status, Status::Missing);
    assert!(
        switch.detail.contains("Downloads/switch"),
        "{}",
        switch.detail
    );
    assert_eq!(named(&report, "watch folder: ps3").status, Status::Missing);
    assert!(matches!(
        report.gate(Feature::Import, Targets::All),
        Gate::Stop { .. }
    ));
}

#[test]
fn the_es_de_rom_folder_of_a_watched_system_must_be_there_and_writable() {
    let fixture = Fixture::new();
    watching(&fixture);
    with_esde(&fixture);
    let ps3 = fixture.home.path().join("roms/ps3");
    close_folder(&ps3);

    let report = fixture.examine_import(&ImportKit::importing(&["switch", "ps3"]));
    reopen_folder(&ps3);

    assert_eq!(
        named(&report, "ES-DE ROM folder: switch").status,
        Status::Ready
    );
    let closed = named(&report, "ES-DE ROM folder: ps3");
    assert_eq!(closed.status, Status::Missing);
    assert!(closed.detail.contains("roms/ps3"), "{}", closed.detail);
}

#[test]
fn without_es_de_the_rom_folders_are_missing() {
    let fixture = Fixture::new();
    watching(&fixture);

    let report = fixture.examine_import(&ImportKit::importing(&["switch"]));

    let check = named(&report, "ES-DE ROM folder: switch");
    assert_eq!(check.status, Status::Missing);
    assert!(
        check.detail.contains("ES-DE was not found"),
        "{}",
        check.detail
    );
}

#[test]
fn a_missing_7z_or_notify_send_is_a_warning_and_never_stops_the_command() {
    let fixture = Fixture::new();
    watching(&fixture);
    with_esde(&fixture);
    let mut kit = ImportKit::importing(&["switch"]);
    kit.seven_zip = Err("7z is not on PATH".to_owned());
    kit.notify_send = Err("notify-send is not on PATH".to_owned());

    let report = fixture.examine_import(&kit);

    let seven = named(&report, "7z");
    assert_eq!(seven.status, Status::Warning);
    assert!(
        seven.detail.contains("archives will fail")
            && seven.detail.contains("loose files still import"),
        "{}",
        seven.detail
    );
    assert_eq!(named(&report, "notify-send").status, Status::Warning);
    assert!(matches!(
        report.gate(Feature::Import, Targets::Each),
        Gate::Go { .. }
    ));
    let found = fixture.examine_import(&ImportKit::importing(&["switch"]));
    assert_eq!(named(&found, "7z").status, Status::Ready);
    assert_eq!(named(&found, "notify-send").status, Status::Ready);
}

#[test]
fn a_system_with_no_importer_is_listed_as_not_supported_yet_and_asks_for_nothing() {
    let fixture = Fixture::new();
    watching(&fixture);

    let report = fixture.examine_import(&ImportKit::importing(&[]));

    let ps4 = named(&report, "import: ps4");
    assert_eq!(ps4.status, Status::Ready);
    assert!(ps4.detail.contains("not supported yet"), "{}", ps4.detail);
    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("watch folder")
                || check.name.starts_with("ES-DE ROM folder")),
        "{:#?}",
        checks(&report)
    );
    assert!(report.is_ready());
}
