//! `doctor` on PCSX2's fixture homes: its installs with their versions, and what its entries
//! need at each install's version.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::appimage::StandIn;
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

fn examine_with(fixture: &str, pcsx2_toml: &str, runtime: StandIn) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture(fixture),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/pcsx2.toml", pcsx2_toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
}

fn examine(fixture: &str, pcsx2_toml: &str) -> Report {
    examine_with(fixture, pcsx2_toml, StandIn::new().release("v2.9.219"))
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

const INI: &str = "[\"PCSX2.ini\".\"EmuCore/GS\"]\nhw_mipmap = true\n";

#[test]
fn a_pcsx2_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("pcsx2-appimage", "AppImage, version 2.9.219"),
        ("pcsx2-flatpak", "Flatpak, version 2.9.219"),
        ("pcsx2-native", "native, version 2.9.219"),
    ] {
        let install = check(&examine(home, INI), "install of pcsx2");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_is_listed_with_its_version_unknown() {
    let report = examine_with("pcsx2-appimage", INI, StandIn::unrunnable());

    let install = check(&report, "install of pcsx2");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}

#[test]
fn writing_a_key_dropped_by_the_installs_release_is_reported_naming_that_release() {
    let toml = "[\"PCSX2.ini\".EmuCore]\nMcdFolderAutoManage = true\n";

    // 2.9.219 is after 2.7.64, which dropped it.
    let translations = check(&examine("pcsx2-native", toml), "translations of pcsx2");

    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("was dropped in 2.7.64"),
        "{}",
        translations.detail
    );
}

#[test]
fn a_named_renderer_is_translated_at_a_known_version_and_refused_at_an_unknown_one() {
    let named = "[\"PCSX2.ini\".\"EmuCore/GS\"]\nRenderer = \"vk\"\n";

    let known = check(&examine("pcsx2-native", named), "translations of pcsx2");
    let unknown = check(
        &examine_with("pcsx2-appimage", named, StandIn::unrunnable()),
        "translations of pcsx2",
    );

    assert_eq!(known.status, Status::Ready, "{}", known.detail);
    assert_eq!(unknown.status, Status::Missing);
    assert!(
        unknown.detail.contains("could not be read"),
        "{}",
        unknown.detail
    );
}

#[test]
fn a_per_game_entry_does_not_need_its_file_to_exist() {
    let toml =
        "[game.SCUS-97113_6F8545DB.\"GameSettings.ini\".\"EmuCore/GS\"]\nupscale_multiplier = 3\n";
    let report = examine("pcsx2-native", toml);
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used");
    };
    assert!(
        checks.iter().all(|c| c.status != Status::Missing),
        "{checks:#?}"
    );
}

#[test]
fn an_install_that_never_ran_has_files_a_first_run_creates() {
    let files = check(&examine("pcsx2-never-run", INI), "files of pcsx2");
    assert_eq!(files.status, Status::Warning);
    assert!(
        files.detail.contains("PCSX2.ini is not at"),
        "{}",
        files.detail
    );
}
