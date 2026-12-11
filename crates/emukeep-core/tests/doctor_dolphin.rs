//! `doctor` on Dolphin's fixture homes: its installs with their versions, and what its entries
//! need at each install's version.

mod support;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

fn examine(fixture: &str, dolphin_toml: &str) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture(fixture),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/dolphin.toml", dolphin_toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    fixture.examine_with(&AdapterRegistry::on(host))
}

fn check(report: &Report, name: &str) -> Check {
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used");
    };
    checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {checks:#?}"))
        .clone()
}

const GFX: &str = "[\"GFX.ini\".Settings]\nShowFPS = true\n";

#[test]
fn a_dolphin_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("dolphin-native", "native, version 2603a"),
        ("dolphin-legacy", "native, version unknown"),
    ] {
        let report = examine(home, GFX);
        let install = check(&report, "install of dolphin");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn writing_a_key_dropped_by_the_installs_release_is_reported_naming_that_release() {
    let toml = "[\"Dolphin.ini\".Core]\nAudioStretch = false\n";

    // 2603a is after 2506, which dropped it.
    let translations = check(&examine("dolphin-native", toml), "translations of dolphin");

    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("was dropped in 2506"),
        "{}",
        translations.detail
    );
    assert!(translations.detail.contains("version 2603a"));
}

#[test]
fn removing_a_dropped_key_is_fine() {
    let toml = "[\"Dolphin.ini\".Core]\nAudioStretch = { unset = true }\n";
    let translations = check(&examine("dolphin-native", toml), "translations of dolphin");
    assert_eq!(
        translations.status,
        Status::Ready,
        "{}",
        translations.detail
    );
}

#[test]
fn an_install_with_no_readable_version_still_writes_native_values_but_not_names() {
    let native = "[\"GFX.ini\".Settings]\nAspectRatio = 3\nInternalResolution = 2\n";
    let named = "[\"GFX.ini\".Settings]\nAspectRatio = \"stretch\"\n";

    let ok = check(
        &examine("dolphin-legacy", native),
        "translations of dolphin",
    );
    let refused = check(&examine("dolphin-legacy", named), "translations of dolphin");

    // A tabled key cannot be vouched for at an unknown version, as a number or as a name; the
    // entry itself is still written as it is.
    assert!(
        refused.detail.contains("could not be read"),
        "{}",
        refused.detail
    );
    assert_eq!(refused.status, Status::Missing);
    assert!(ok.detail.contains("could not be read"), "{}", ok.detail);
}

#[test]
fn a_per_game_entry_does_not_need_its_file_to_exist() {
    let toml = "[game.GM4E01.\"GameSettings.ini\".Video_Settings]\nMSAA = \"0x00000002\"\n";
    let report = examine("dolphin-native", toml);
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used");
    };
    assert!(
        checks.iter().all(|c| c.status != Status::Missing),
        "{checks:#?}"
    );
}
