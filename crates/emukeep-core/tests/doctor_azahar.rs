//! `doctor` on Azahar's fixture homes: its installs with their versions, and what its entries
//! need at each install's version.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::appimage::StandIn;
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

fn examine_with(fixture: &str, azahar_toml: &str, runtime: StandIn) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture(fixture),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/azahar.toml", azahar_toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
}

fn examine(fixture: &str, azahar_toml: &str) -> Report {
    examine_with(
        fixture,
        azahar_toml,
        StandIn::new().azahar_release("2127.1.1"),
    )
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

const INI: &str = "[\"qt-config.ini\".Renderer]\nframe_limit = 50\n";

#[test]
fn an_azahar_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("azahar-appimage", "AppImage, version 2127.1.1"),
        ("azahar-flatpak", "Flatpak, version 2127.1.1"),
        ("azahar-native", "native, version 2127.1.1"),
    ] {
        let install = check(&examine(home, INI), "install of azahar");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_is_listed_with_its_version_unknown() {
    let report = examine_with("azahar-appimage", INI, StandIn::unrunnable());

    let install = check(&report, "install of azahar");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}

#[test]
fn a_name_is_translated_at_every_install_and_the_old_vsync_name_is_reported_with_its_release() {
    let named = "[\"qt-config.ini\".Layout]\nlayout_option = \"hybrid\"\n";
    let translations = check(&examine("azahar-native", named), "translations of azahar");
    assert_eq!(
        translations.status,
        Status::Ready,
        "{}",
        translations.detail
    );

    let old = "[\"qt-config.ini\".Renderer]\nuse_vsync_new = true\n";
    let translations = check(&examine("azahar-native", old), "translations of azahar");
    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("was dropped in 2124"),
        "{}",
        translations.detail
    );
}

#[test]
fn an_unknown_version_is_a_gap_for_a_name_and_not_for_a_number() {
    let with = |value: &str| {
        let toml = format!("[\"qt-config.ini\".Layout]\nlayout_option = {value}\n");
        let report = examine_with("azahar-appimage", &toml, StandIn::unrunnable());
        check(&report, "translations of azahar")
    };
    let name = with("\"hybrid\"");
    assert_ne!(name.status, Status::Ready);
    assert!(name.detail.contains("so 1 translated"), "{}", name.detail);
    let number = with("5");
    assert_eq!(number.status, Status::Ready, "apply writes it");
    assert_eq!(number.detail, "no entry needs a translation");
}
