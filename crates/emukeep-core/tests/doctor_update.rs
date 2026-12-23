//! What `doctor` says `check-update` and `update` need: gamescope's headless backend for an
//! emulator that opens a window, a new enough Flatpak for a Flatpak install, GitHub's API with its
//! rate limit, and the room a candidate takes. Each is ready, a warning or missing, with a fix.

mod support;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Gate, Report, Status, Targets, Usage};
use emukeep_core::update::Budget;
use support::contract::FakeProcesses;
use support::doctor::{Fixture, Tools};
use support::homes::Home;

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n";

fn examine(home: &str, tools: &Tools) -> (Fixture, Report) {
    let fixture = Fixture {
        home: Home::from_fixture(home),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/eden.toml", EDEN);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let report = fixture.examine_update(&AdapterRegistry::on(host), tools);
    (fixture, report)
}

fn checks(report: &Report) -> Vec<Check> {
    let Usage::Used(checks) = report.usage(Feature::Update) else {
        panic!(
            "check-update is not used: {:?}",
            report.usage(Feature::Update)
        );
    };
    checks.clone()
}

fn named(report: &Report, name: &str) -> Check {
    checks(report)
        .into_iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", checks(report)))
}

#[test]
fn a_machine_with_everything_is_ready_for_an_emulator_that_opens_a_window() {
    let (_home, report) = examine("eden-native", &Tools::default());

    assert_eq!(named(&report, "gamescope for eden").status, Status::Ready);
    assert_eq!(
        named(&report, "GitHub API for --candidate").status,
        Status::Ready
    );
    assert_eq!(
        named(&report, "disk space for candidates").status,
        Status::Ready
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Go { .. }
    ));
}

#[test]
fn a_gamescope_without_a_headless_backend_is_missing_with_a_fix_and_stops_the_command() {
    let tools = Tools {
        gamescope: Err("this gamescope has no headless backend (--backend headless)".to_owned()),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &tools);

    let check = named(&report, "gamescope for eden");
    assert_eq!(check.status, Status::Missing);
    assert!(check.fix.is_some());
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Stop { .. }
    ));
}

#[test]
fn a_flatpak_install_needs_flatpak_1_14_10_and_an_older_one_is_missing() {
    let old = Tools {
        flatpak: Ok(vec![1, 14, 8]),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-flatpak", &old);
    assert_eq!(named(&report, "flatpak for eden").status, Status::Missing);

    let exact = Tools {
        flatpak: Ok(vec![1, 14, 10]),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-flatpak", &exact);
    assert_eq!(named(&report, "flatpak for eden").status, Status::Ready);
}

#[test]
fn flatpak_is_not_asked_about_for_an_install_that_is_not_one() {
    let (_home, report) = examine("eden-native", &Tools::default());

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("flatpak"))
    );
}

#[test]
fn a_low_rate_limit_or_an_unreachable_github_or_little_room_only_warn() {
    let tools = Tools {
        github: Ok(Budget {
            remaining: 2,
            limit: 60,
            resets: "2026-12-23 14:00:00 UTC".to_owned(),
        }),
        space: Ok(10_000_000),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &tools);
    let github = named(&report, "GitHub API for --candidate");
    assert_eq!(github.status, Status::Warning);
    assert!(
        github.detail.contains("2026-12-23 14:00:00 UTC"),
        "{}",
        github.detail
    );
    assert_eq!(
        named(&report, "disk space for candidates").status,
        Status::Warning
    );

    let offline = Tools {
        github: Err("no route".to_owned()),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &offline);
    assert_eq!(
        named(&report, "GitHub API for --candidate").status,
        Status::Warning
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Go { .. }
    ));
}

#[test]
fn a_channel_the_emulators_releases_do_not_have_is_missing_naming_the_ones_there_are() {
    let fixture = Fixture {
        home: Home::from_fixture("cemu-native"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file(
        "emulators/cemu.toml",
        "[\"settings.xml\".content]\ncheck_update = false\n",
    );
    fixture.intent_file("emukeep.toml", "[update.cemu]\nchannel = \"preveiw\"\n");
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };

    let report = fixture.examine_update(&AdapterRegistry::on(host), &Tools::default());

    let channel = named(&report, "update channel for cemu");
    assert_eq!(channel.status, Status::Missing);
    assert!(
        channel.detail.contains("stable, preview"),
        "{}",
        channel.detail
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("cemu")),
        Gate::Stop { .. }
    ));
}
