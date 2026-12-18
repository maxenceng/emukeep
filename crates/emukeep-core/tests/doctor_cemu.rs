//! `doctor` on Cemu's fixture homes: its installs with their versions.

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
    fixture.intent_file("emulators/cemu.toml", toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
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

const TOML: &str = "[\"settings.xml\".content]\ncheck_update = false\n";

#[test]
fn a_cemu_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("cemu-appimage", "AppImage, version 2.6"),
        ("cemu-flatpak", "Flatpak, version 2.6"),
        ("cemu-native", "native, version 2.6"),
    ] {
        let runtime = StandIn::new().member("usr/bin/Cemu", b"\0Cemu 2.6\0");
        let install = check(&examine_with(home, TOML, runtime), "install of cemu");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_is_listed_with_its_version_unknown() {
    let report = examine_with("cemu-appimage", TOML, StandIn::unrunnable());

    let install = check(&report, "install of cemu");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}
