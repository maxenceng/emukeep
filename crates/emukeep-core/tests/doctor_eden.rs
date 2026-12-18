//! `doctor` on Eden's fixture homes: its installs with their versions, and what its entries need
//! at each install's version.

mod support;

use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::appimage::StandIn;
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

fn examine_with(fixture: &str, eden_toml: &str, runtime: StandIn) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture(fixture),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/eden.toml", eden_toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
}

fn examine(fixture: &str, eden_toml: &str) -> Report {
    examine_with(fixture, eden_toml, StandIn::new().eden_release("v0.2.1"))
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

const INI: &str = "[\"qt-config.ini\".Renderer]\nvulkan_device = 1\n";

#[test]
fn an_eden_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("eden-appimage", "AppImage, version 0.2.1"),
        ("eden-flatpak", "Flatpak, version 0.2.1"),
        ("eden-native", "native, version 0.2.1"),
    ] {
        let install = check(&examine(home, INI), "install of eden");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_is_listed_with_its_version_unknown() {
    let report = examine_with("eden-appimage", INI, StandIn::unrunnable());

    let install = check(&report, "install of eden");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}

#[test]
fn writing_a_key_dropped_by_the_installs_release_is_reported_naming_that_release() {
    let toml = "[\"qt-config.ini\".Cpu]\nuse_fast_cpu_time = true\n";

    let translations = check(&examine("eden-native", toml), "translations of eden");

    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("was dropped in 0.1.0-rc1"),
        "{}",
        translations.detail
    );
}
