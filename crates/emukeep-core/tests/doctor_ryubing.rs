//! `doctor` on Ryubing's fixture homes: its installs with their versions and the files its
//! entries need.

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
    fixture.intent_file("emulators/ryubing.toml", toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
}

fn examine(fixture: &str, toml: &str) -> Report {
    examine_with(
        fixture,
        toml,
        StandIn::new().ryubing_release("1.4.15+5716537"),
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

const CFG: &str = "[\"Config.json\"]\nres_scale = 2\n";

#[test]
fn a_ryubing_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("ryubing-tarball", "tarball, version 1.4"),
        ("ryubing-appimage", "AppImage, version 1.4.15"),
        ("ryubing-flatpak", "Flatpak, version 1.3.3"),
        ("ryubing-native", "native, version 1.4"),
    ] {
        let install = check(&examine(home, CFG), "install of ryubing");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_install_whose_version_cannot_be_read_is_listed_with_the_version_unknown() {
    let report = examine_with("ryubing-appimage", CFG, StandIn::unrunnable());

    let install = check(&report, "install of ryubing");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}

#[test]
fn an_install_that_never_ran_is_listed_and_its_files_are_reported_not_found() {
    let report = examine("ryubing-never-run", CFG);

    let install = check(&report, "install of ryubing");
    assert_eq!(install.detail, "tarball, version 1.4");
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used");
    };
    assert!(
        checks
            .iter()
            .any(|c| c.detail.contains("Config.json") && c.status != Status::Ready),
        "{checks:#?}"
    );
}

#[test]
fn an_entry_apply_would_refuse_is_missing_with_the_reason_apply_gives() {
    for (entry, reason) in [
        ("aspect_ratio = \"16:9\"", "Fixed16x9"),
        ("docked_mode = \"yes\"", "true or false"),
        ("audio_volume = { unset = true }", "cannot be unset"),
        ("gdb_stub_port = 70000", "0 to 65535"),
    ] {
        for toml in [
            format!("[\"Config.json\"]\n{entry}\n"),
            format!("[game.01007300020fa000.\"Config.json\"]\n{entry}\n"),
        ] {
            if toml.starts_with("[game") && entry.starts_with("gdb") {
                // Read from the global file only, so refused when the intent loads.
                continue;
            }
            let report = examine("ryubing-tarball", &toml);

            let entries = check(&report, "entries of ryubing");

            assert_eq!(entries.status, Status::Missing, "{toml}");
            assert!(entries.detail.contains(reason), "{}", entries.detail);
            assert!(entries.fix.is_some());
            assert!(!report.is_ready());
        }
    }
}

#[test]
fn an_entry_apply_only_warns_of_is_ready_and_says_the_warning() {
    let report = examine(
        "ryubing-tarball",
        "[\"Config.json\"]\nsome_newer_key = true\n",
    );

    let entries = check(&report, "entries of ryubing");

    assert_eq!(entries.status, Status::Ready);
    assert!(
        entries.messages[0].contains("some_newer_key"),
        "{entries:?}"
    );
    assert!(report.is_ready());
}

#[test]
fn entries_with_nothing_to_say_of_have_no_check() {
    let report = examine("ryubing-tarball", CFG);
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used");
    };
    assert!(checks.iter().all(|c| c.name != "entries of ryubing"));
}
