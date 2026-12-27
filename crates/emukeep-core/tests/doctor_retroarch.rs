//! `doctor` on RetroArch's fixture homes: its installs with their versions, the files its entries
//! need, and what its entries need at each install's version.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::appimage::StandIn;
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

fn examine_with(fixture: &str, toml: &str, runtime: StandIn) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture(fixture),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/retroarch.toml", toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
}

fn examine(fixture: &str, toml: &str) -> Report {
    examine_with(fixture, toml, StandIn::new().retroarch_release("1.22.2"))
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

const CFG: &str = "[\"retroarch.cfg\"]\nvideo_driver = \"gl\"\n";

#[test]
fn a_retroarch_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("retroarch-appimage", "AppImage, version 1.22.2"),
        ("retroarch-flatpak", "Flatpak, version 1.22.2"),
        ("retroarch-native", "native, version 1.22.2"),
    ] {
        let install = check(&examine(home, CFG), "install of retroarch");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_is_listed_with_its_version_unknown() {
    let report = examine_with("retroarch-appimage", CFG, StandIn::unrunnable());

    let install = check(&report, "install of retroarch");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}

#[test]
fn the_files_a_cores_entries_need_are_found_by_the_adapter_and_one_not_yet_made_is_fine() {
    let toml = "[\"retroarch.cfg\"]\nvideo_driver = \"gl\"\n[\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n\
                [\"Flycast/Sports.opt\"]\nreicast_texupscale = \"3\"\n";
    let files = check(&examine("retroarch-native", toml), "files of retroarch");
    assert_eq!(files.status, Status::Ready, "{}", files.detail);
}

#[test]
fn a_core_nothing_names_is_a_gap_naming_it() {
    let toml = "[\"Flycats.opt\"]\nreicast_texupscale = \"2\"\n";
    let files = check(&examine("retroarch-native", toml), "files of retroarch");
    assert_eq!(files.status, Status::Missing);
    assert!(files.detail.contains("`Flycats`"), "{}", files.detail);
}

#[test]
fn a_never_run_install_has_no_retroarch_cfg_which_a_first_run_creates() {
    let report = examine_with(
        "retroarch-never-run",
        CFG,
        StandIn::new().retroarch_release("1.22.2"),
    );
    let files = check(&report, "files of retroarch");
    assert_eq!(files.status, Status::Warning);
    assert!(
        files.detail.contains("retroarch.cfg is not at"),
        "{}",
        files.detail
    );
}

#[test]
fn a_name_is_translated_at_every_install_and_an_old_turbo_name_is_reported_with_its_release() {
    let named = "[\"retroarch.cfg\"]\naspect_ratio_index = \"16_9\"\n[\"Flycast.cfg\"]\naspect_ratio_index = \"core\"\n";
    let translations = check(
        &examine("retroarch-native", named),
        "translations of retroarch",
    );
    assert_eq!(
        translations.status,
        Status::Ready,
        "{}",
        translations.detail
    );

    let old = "[\"retroarch.cfg\"]\ninput_duty_cycle = 6\n";
    let translations = check(
        &examine("retroarch-native", old),
        "translations of retroarch",
    );
    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("was dropped in 1.21"),
        "{}",
        translations.detail
    );
}

#[test]
fn an_unknown_version_is_a_gap_for_a_name_and_not_for_a_number() {
    let with = |value: &str| {
        let toml = format!("[\"retroarch.cfg\"]\naspect_ratio_index = {value}\n");
        let report = examine_with("retroarch-appimage", &toml, StandIn::unrunnable());
        check(&report, "translations of retroarch")
    };
    let name = with("\"16_9\"");
    assert_ne!(name.status, Status::Ready);
    assert!(name.detail.contains("so 1 translated"), "{}", name.detail);
    let number = with("1");
    assert_eq!(number.status, Status::Ready, "apply writes it");
}

#[test]
fn a_cores_file_on_an_install_that_never_ran_is_a_gap_naming_the_missing_retroarch_cfg() {
    let report = examine_with(
        "retroarch-never-run",
        "[\"Flycast.opt\"]\nreicast_texupscale = \"2\"\n",
        StandIn::new().retroarch_release("1.22.2"),
    );
    let files = check(&report, "files of retroarch");
    assert_eq!(files.status, Status::Missing);
    assert!(files.detail.contains("retroarch.cfg"), "{}", files.detail);
}

#[test]
fn a_name_a_core_override_cannot_have_is_reported_by_that_cores_file() {
    let toml = "[\"Flycast.cfg\"]\naspect_ratio_index = \"banana\"\n";
    let translations = check(
        &examine("retroarch-native", toml),
        "translations of retroarch",
    );
    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("Flycast.cfg"),
        "{}",
        translations.detail
    );
}
