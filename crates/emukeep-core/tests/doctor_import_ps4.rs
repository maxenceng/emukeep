//! `doctor` under `import` when `ps4` has an importer: shadPS4, its install and addon dirs, the
//! `shadPS4 Game Serial` command of ES-DE's `ps4` system, and `ps4-pkg-tool`.

mod support;

use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use support::doctor::{Fixture, ImportKit};
use support::ps4::Ps4Home;

fn setup() -> (Fixture, Ps4Home) {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nps4 = \"~/Downloads/ps4\"\n",
    );
    let home = Ps4Home::in_home(fixture.home.path());
    std::fs::create_dir_all(home.path("Downloads/ps4")).expect("folder");
    (fixture, home)
}

fn examine(fixture: &Fixture, home: &Ps4Home, kit: &ImportKit) -> Report {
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
    ImportKit::importing(&["ps4"])
}

fn ready(report: &Report) {
    for name in [
        "shadPS4",
        "shadPS4 install dir",
        "shadPS4 addon dir",
        "ES-DE command: ps4",
        "ps4-pkg-tool",
        "ES-DE ROM folder: ps4",
    ] {
        let check = named(report, name);
        assert_eq!(check.status, Status::Ready, "{check:?}");
    }
}

#[test]
fn ps4_is_no_longer_reported_as_not_supported_and_everything_it_needs_is_ready() {
    let (fixture, home) = setup();

    let report = examine(&fixture, &home, &kit());

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.detail.contains("not supported yet")),
        "{:#?}",
        checks(&report)
    );
    ready(&report);
    assert!(
        named(&report, "shadPS4 install dir")
            .detail
            .contains(&home.path("games").display().to_string())
    );
}

#[test]
fn no_shadps4_is_a_warning_and_the_import_of_other_systems_still_goes() {
    let (fixture, home) = setup();
    home.without_shadps4();

    let report = examine(&fixture, &home, &kit());

    let check = named(&report, "shadPS4");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("shadPS4 was not found"), "{check:?}");
    assert!(matches!(
        report.gate(Feature::Import, Targets::All),
        Gate::Go { .. }
    ));
}

#[test]
fn an_install_dir_that_is_unset_missing_or_not_writable_is_a_warning() {
    let (fixture, home) = setup();

    home.shadps4_config(&[("games", false)], Some("dlc"));
    let unset = examine(&fixture, &home, &kit());
    assert_eq!(named(&unset, "shadPS4 install dir").status, Status::Warning);
    assert!(
        named(&unset, "shadPS4 install dir")
            .detail
            .contains("no enabled install dir")
    );

    home.shadps4_config(&[("nowhere", true)], Some("dlc"));
    let missing = examine(&fixture, &home, &kit());
    let check = named(&missing, "shadPS4 install dir");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("was not found"), "{check:?}");
}

#[test]
fn an_install_dir_that_cannot_be_written_is_a_warning() {
    let (fixture, home) = setup();
    emukeep_testkit::close_folder(&home.path("games"));
    // A superuser writes anywhere: the check cannot fail there.
    if rustix::process::geteuid().is_root() {
        return;
    }

    let report = examine(&fixture, &home, &kit());

    let check = named(&report, "shadPS4 install dir");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("not writable"), "{check:?}");
    emukeep_testkit::reopen_folder(&home.path("games"));
}

#[test]
fn an_addon_dir_that_is_unset_or_missing_is_a_warning() {
    let (fixture, home) = setup();

    home.shadps4_config(&[("games", true)], None);
    let unset = examine(&fixture, &home, &kit());
    assert_eq!(named(&unset, "shadPS4 addon dir").status, Status::Warning);
    assert!(
        named(&unset, "shadPS4 addon dir")
            .detail
            .contains("no addon dir")
    );

    home.shadps4_config(&[("games", true)], Some("nowhere"));
    let missing = examine(&fixture, &home, &kit());
    assert_eq!(named(&missing, "shadPS4 addon dir").status, Status::Warning);
}

#[test]
fn a_ps4_system_without_the_game_serial_command_fails_the_check_naming_the_custom_system_file() {
    let (fixture, home) = setup();
    home.write(
        "ES-DE/custom_systems/es_systems.xml",
        "<systemList><system><name>ps4</name><fullname>PS4</fullname><path>%ROMPATH%/ps4</path><extension>.ps4</extension><command label=\"Mine\">/bin/true %ROM%</command><platform>ps4</platform><theme>ps4</theme></system></systemList>",
    );

    let report = examine(&fixture, &home, &kit());

    let check = named(&report, "ES-DE command: ps4");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(
        check.detail.contains("shadPS4 Game Serial (Standalone)"),
        "{check:?}"
    );
    assert!(
        check.detail.contains("custom_systems/es_systems.xml"),
        "{check:?}"
    );
    assert!(matches!(
        report.gate(Feature::Import, Targets::All),
        Gate::Go { .. }
    ));
}

#[test]
fn without_es_de_the_command_check_is_a_warning_not_ready() {
    let (fixture, home) = setup();
    std::fs::remove_dir_all(home.path("ES-DE")).expect("remove");

    let report = examine(&fixture, &home, &kit());

    let check = named(&report, "ES-DE command: ps4");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(check.detail.contains("ES-DE was not found"), "{check:?}");
}

#[test]
fn a_missing_ps4_pkg_tool_is_a_warning_that_names_it_and_says_folders_still_import() {
    let (fixture, home) = setup();
    let mut kit = kit();
    kit.ps4_pkg_tool = Err("ps4-pkg-tool is not on PATH".to_owned());

    let report = examine(&fixture, &home, &kit);

    let check = named(&report, "ps4-pkg-tool");
    assert_eq!(check.status, Status::Warning, "{check:?}");
    assert!(
        check.detail.contains("ps4-pkg-tool is not on PATH"),
        "{check:?}"
    );
    assert!(
        check.detail.contains("extracted folders still import"),
        "{check:?}"
    );
    assert!(
        check
            .fix
            .as_deref()
            .unwrap_or("")
            .contains("[import.tools] ps4-pkg-tool")
    );
}

#[test]
fn the_tool_the_intent_names_is_the_one_asked_for() {
    let (fixture, home) = setup();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nps4 = \"~/Downloads/ps4\"\n[import.tools]\nps4-pkg-tool = \"/opt/p/tool\"\n",
    );
    let kit = kit();

    let report = examine(&fixture, &home, &kit);

    let check = named(&report, "ps4-pkg-tool");
    assert_eq!(check.status, Status::Ready, "{check:?}");
    assert!(check.detail.contains("/opt/p/tool"), "{check:?}");
}

#[test]
fn nothing_ps4_is_checked_when_ps4_is_not_watched() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emukeep.toml",
        "[import.watch]\nswitch = \"~/Downloads/switch\"\n",
    );
    let home = Ps4Home::in_home(fixture.home.path());
    std::fs::create_dir_all(home.path("Downloads/switch")).expect("folder");

    let report = examine(&fixture, &home, &ImportKit::importing(&["switch", "ps4"]));

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.contains("shadPS4") || check.name == "ps4-pkg-tool"),
        "{:#?}",
        checks(&report)
    );
}
