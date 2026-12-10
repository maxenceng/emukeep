//! `doctor` on fixture homes: what it reports per feature, and that it changes nothing.

mod support;

use emukeep_core::adapters::InstallKind;
use emukeep_core::doctor::{Feature, Gate, Status, Usage};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, Unlistable, WithEden, eden_install, snapshot};

#[test]
fn no_intent_dir_is_missing_with_the_locate_message() {
    let fixture = Fixture::new();

    let report = fixture.examine();

    assert!(!report.passes());
    let intent = report.intent();
    assert_eq!(intent.status, Status::Missing);
    assert_eq!(
        intent.detail,
        format!(
            "the intent dir {} (from HOME) does not exist",
            fixture.intent_dir().display()
        )
    );
    assert_eq!(report.usage(Feature::Apply), &Usage::NotKnown);
}

const RPCS3: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
                     [process]\nname = \"rpcs3\"\n";

#[test]
fn an_intent_that_does_not_load_is_missing_with_the_loader_messages() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/nowhere.toml", "x = 1\n");

    let report = fixture.examine();

    assert!(!report.passes());
    assert_eq!(report.intent().status, Status::Missing);
    assert_eq!(
        report.intent().messages,
        vec![
            "emulators/nowhere.toml:1: no named adapter is `nowhere`: rename the file to a known \
             emulator, or declare its files in [paths] for the generic file adapter"
        ]
    );
}

#[test]
fn each_target_reports_its_install_kind_and_version() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    let install = check(&report, "install of rpcs3");
    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "declared, version unknown");
    assert!(report.passes());
}

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n";

#[test]
fn a_target_with_no_install_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    let install = check(&report, "install of eden");
    assert_eq!(install.status, Status::Missing);
    assert_eq!(install.detail, "no install was found");
    assert!(!report.passes());
}

#[test]
fn an_install_shows_its_kind_and_version_as_the_target_writes_it() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![eden_install(InstallKind::Flatpak, "v0.0.4-rc3")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    assert_eq!(
        check(&report, "install of eden").detail,
        "Flatpak, version 0.0.4-rc3"
    );
}

#[test]
fn an_entry_with_no_translation_at_the_install_version_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![eden_install(InstallKind::Flatpak, "0.3.0")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    let translations = check(&report, "translations of eden");
    assert_eq!(translations.status, Status::Missing);
    assert_eq!(
        translations.detail,
        "qt-config.ini › Renderer › resolution_setup = \"2x\" has no translation at version 0.3.0"
    );
    assert!(!report.passes());
}

#[test]
fn entries_translated_at_the_install_version_are_ready() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![eden_install(InstallKind::Flatpak, "0.1.0")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    let translations = check(&report, "translations of eden");
    assert_eq!(translations.status, Status::Ready);
    assert!(report.passes());
}

#[test]
fn a_name_the_table_does_not_hold_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/eden.toml",
        "[\"qt-config.ini\".Renderer]\nresolution_setup = \"9x\"\n",
    );
    let installs = vec![eden_install(InstallKind::Flatpak, "0.1.0")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    let translations = check(&report, "translations of eden");
    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations
            .detail
            .contains("`9x` is not a value at version 0.1.0"),
        "{}",
        translations.detail
    );
}

#[test]
fn a_target_with_no_version_scheme_has_no_translation_check() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is used");
    };
    assert!(checks.iter().all(|c| !c.name.starts_with("translations")));
}

#[test]
fn a_running_target_is_a_warning_and_the_report_still_passes() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["bash", "rpcs3"],
        flatpak: vec![],
    });

    let report = fixture.examine();

    let running = check(&report, "rpcs3 not running");
    assert_eq!(running.status, Status::Warning);
    assert_eq!(running.detail, "rpcs3 is running");
    assert!(report.passes());
}

#[test]
fn a_target_that_does_not_run_is_ready() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    assert_eq!(check(&report, "rpcs3 not running").status, Status::Ready);
}

#[test]
fn a_run_state_that_cannot_be_known_is_a_warning() {
    let undeclared = Fixture::new();
    undeclared.intent_file(
        "emulators/rpcs3.toml",
        "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n",
    );
    let mut unlistable = Fixture::new();
    unlistable.intent_file("emulators/rpcs3.toml", RPCS3);
    unlistable.processes = Box::new(Unlistable);

    for fixture in [undeclared, unlistable] {
        let report = fixture.examine();
        assert_eq!(check(&report, "rpcs3 not running").status, Status::Warning);
        assert!(report.passes());
    }
}

#[test]
fn doctor_changes_nothing_in_the_home() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.intent_file("emulators/eden.toml", EDEN);
    let before = snapshot(fixture.home.path());

    fixture.examine();
    fixture.examine_with(&WithEden::new(
        fixture.home.path(),
        vec![eden_install(InstallKind::Flatpak, "0.3.0")],
    ));

    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn features_the_intent_does_not_use_are_not_used_and_do_not_fail_it() {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");

    let report = fixture.examine();

    for feature in Feature::ALL {
        assert_eq!(
            report.usage(feature),
            &Usage::NotUsed,
            "{}",
            feature.label()
        );
    }
    assert!(report.passes());
}

#[test]
fn the_gate_stops_a_feature_on_its_missing_checks() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    let Gate::Stop { missing } = report.gate(Feature::Apply) else {
        panic!("apply goes on with no install of eden");
    };
    let names: Vec<_> = missing.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["install of eden"]);
}

#[test]
fn the_gate_lets_a_feature_go_on_with_its_warnings() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });

    let report = fixture.examine();

    let Gate::Go { warnings, intent } = report.gate(Feature::Apply) else {
        panic!("apply stops on a warning");
    };
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].name, "rpcs3 not running");
    assert!(intent.targets().contains_key("rpcs3"));
}

#[test]
fn the_gate_stops_every_feature_when_the_intent_does_not_load() {
    let fixture = Fixture::new();

    let report = fixture.examine();

    for feature in Feature::ALL {
        let Gate::Stop { missing } = report.gate(feature) else {
            panic!("{} goes on without an intent", feature.label());
        };
        assert_eq!(missing, [report.intent()]);
    }
}

fn check<'a>(
    report: &'a emukeep_core::doctor::Report,
    name: &str,
) -> &'a emukeep_core::doctor::Check {
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used: {:?}", report.usage(Feature::Apply));
    };
    checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {checks:#?}"))
}
