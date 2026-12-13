//! `doctor` on DuckStation's fixture homes: its installs with their versions, what its entries
//! need at each install's version, and the data root it may not be using.

mod support;

use std::fs;
use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::appimage::StandIn;
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::homes::Home;

const BINARY: &[u8] = b"\x7fELF\0\x000.1-13119-g77844bb79\x000.1-13119\0";
const INI: &str = "[\"settings.ini\".GPU]\nMultisamples = 4\n";

fn runtime() -> StandIn {
    StandIn::new().member("usr/bin/duckstation-qt", BINARY)
}

fn examine_at(home: Home, toml: &str, env: &[(&str, String)], runtime: StandIn) -> Report {
    let fixture = Fixture {
        home,
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/duckstation.toml", toml);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        env: env
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.into()))
            .collect(),
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host).with_appimage_runtime(Arc::new(runtime));
    fixture.examine_with(&registry)
}

fn examine(fixture: &str, toml: &str) -> Report {
    examine_at(Home::from_fixture(fixture), toml, &[], runtime())
}

fn checks(report: &Report) -> Vec<Check> {
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used");
    };
    checks.clone()
}

fn check(report: &Report, name: &str) -> Check {
    checks(report)
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", checks(report)))
}

const ROOT: &str = "data root of duckstation";

fn write_config(home: &Home, relative: &str) {
    let path = home.path().join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create");
    fs::write(path, "[Main]\n").expect("write");
}

#[test]
fn a_duckstation_target_builds_through_the_registry_and_doctor_lists_its_installs_with_version() {
    for (home, detail) in [
        ("duckstation-appimage", "AppImage, version 0.1-13119"),
        ("duckstation-flatpak", "Flatpak, version 0.1-12640"),
        ("duckstation-native", "native, version 0.1-13119"),
    ] {
        let install = check(&examine(home, INI), "install of duckstation");
        assert_eq!(install.status, Status::Ready, "{home}");
        assert_eq!(install.detail, detail, "{home}");
    }
}

#[test]
fn an_appimage_that_cannot_be_run_is_listed_with_its_version_unknown() {
    let report = examine_at(
        Home::from_fixture("duckstation-appimage"),
        INI,
        &[],
        StandIn::unrunnable(),
    );

    let install = check(&report, "install of duckstation");

    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "AppImage, version unknown");
}

#[test]
fn writing_a_key_dropped_by_the_installs_build_is_reported_naming_that_build() {
    let toml = "[\"settings.ini\".GPU]\nTrueColor = true\n";

    // 13119 is after 8791, which dropped it.
    let translations = check(
        &examine("duckstation-native", toml),
        "translations of duckstation",
    );

    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations.detail.contains("was dropped in 0.1-8791"),
        "{}",
        translations.detail
    );
}

#[test]
fn a_second_data_root_with_a_config_is_warned_about_naming_both() {
    let home = Home::from_fixture("duckstation-native");
    write_config(&home, ".config/duckstation/settings.ini");

    let warned = check(&examine_at(home, INI, &[], runtime()), ROOT);

    assert_eq!(warned.status, Status::Warning);
    assert!(
        warned.detail.contains(".local/share/duckstation"),
        "{}",
        warned.detail
    );
    assert!(
        warned.detail.contains(".config/duckstation"),
        "{}",
        warned.detail
    );
    assert!(!warned.detail.contains("/home/"), "{}", warned.detail);
}

#[test]
fn with_the_xdg_variable_set_the_one_it_names_is_the_one_written_and_the_other_is_warned_about() {
    let home = Home::from_fixture("duckstation-native");
    write_config(&home, "elsewhere/duckstation/settings.ini");
    let elsewhere = home.path().join("elsewhere").display().to_string();

    let warned = check(
        &examine_at(home, INI, &[("XDG_CONFIG_HOME", elsewhere)], runtime()),
        ROOT,
    );

    assert_eq!(warned.status, Status::Warning);
    assert!(
        warned.detail.contains("elsewhere/duckstation"),
        "{}",
        warned.detail
    );
    assert!(
        warned.detail.contains(".local/share/duckstation"),
        "{}",
        warned.detail
    );
}

#[test]
fn a_single_data_root_is_not_warned_about() {
    let report = examine("duckstation-native", INI);

    assert!(
        checks(&report).iter().all(|c| c.name != ROOT),
        "{:#?}",
        checks(&report)
    );
}

#[test]
fn the_flatpaks_own_root_has_no_other_and_the_hosts_config_is_not_one() {
    let home = Home::from_fixture("duckstation-flatpak");
    write_config(&home, ".config/duckstation/settings.ini");
    write_config(&home, ".local/share/duckstation/settings.ini");

    let report = examine_at(home, INI, &[], runtime());

    assert!(
        checks(&report).iter().all(|c| c.name != ROOT),
        "{:#?}",
        checks(&report)
    );
}

#[test]
fn an_appimage_and_a_native_install_of_one_data_root_are_warned_about_once() {
    let home = Home::from_fixture("duckstation-appimage");
    write_config(&home, ".config/duckstation/settings.ini");
    fs::create_dir_all(home.path().join("usr/bin")).expect("create");
    fs::write(home.path().join("usr/bin/duckstation-qt"), BINARY).expect("write");

    let report = examine_at(home, INI, &[], runtime());

    let warned: Vec<_> = checks(&report)
        .into_iter()
        .filter(|c| c.name == ROOT)
        .collect();
    assert_eq!(warned.len(), 1, "{warned:#?}");
}
