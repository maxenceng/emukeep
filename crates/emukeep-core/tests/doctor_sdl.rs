//! `doctor`'s SDL3 check: whether each emulator's own libSDL3 loads, as the command that runs
//! `doctor` found out and handed in. A fake stands in for it, so no test loads SDL.

mod support;

use std::cell::RefCell;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{
    Check, Feature, Gate, Report, SdlFinding, SdlInstall, SdlResult, Status, Targets, Usage,
};
use support::doctor::Fixture;
use support::homes::Home;

const NAME: &str = "SDL3 loadable";
const INI: &str = "[\"qt-config.ini\".Renderer]\nvulkan_device = 1\n";

fn install(label: &str, result: SdlResult) -> SdlInstall {
    SdlInstall {
        label: label.to_owned(),
        emulator_sdl_major: 3,
        result,
    }
}

/// The report of the Eden native fixture with `finding` as what loading its SDL3 found.
fn examine(finding: SdlFinding) -> (Report, Vec<String>) {
    let fixture = Fixture {
        home: Home::from_fixture("eden-native"),
        processes: Box::new(support::contract::FakeProcesses::default()),
    };
    fixture.intent_file("emulators/eden.toml", INI);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host);
    let asked = RefCell::new(Vec::new());
    let report = fixture.examine_sdl(&registry, &|target, _| {
        asked.borrow_mut().push(target.to_owned());
        finding.clone()
    });
    (report, asked.into_inner())
}

fn checks(report: &Report, feature: Feature) -> Vec<Check> {
    match report.usage(feature) {
        Usage::Used(checks) => checks.iter().filter(|c| c.name == NAME).cloned().collect(),
        other => panic!("{other:?}"),
    }
}

fn own() -> SdlFinding {
    SdlFinding::Installs(vec![install(
        "Flatpak",
        SdlResult::OwnCopy {
            library: "/app/lib/libSDL3.so.0".to_owned(),
        },
    )])
}

#[test]
fn the_emulators_own_copy_that_loads_is_ready_under_launch_and_pads() {
    let (report, _) = examine(own());

    for feature in [Feature::Launch, Feature::Pads] {
        let found = checks(&report, feature);
        assert_eq!(found.len(), 1, "{feature:?}");
        assert_eq!(found[0].status, Status::Ready);
        assert_eq!(found[0].target.as_deref(), Some("eden"));
        assert!(
            found[0].detail.contains("/app/lib/libSDL3.so.0"),
            "{found:?}"
        );
    }
}

#[test]
fn an_sdl_that_cannot_be_told_is_missing_with_the_reason() {
    let (report, _) = examine(SdlFinding::Unknown("the table does not parse".to_owned()));

    let found = checks(&report, Feature::Launch);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].status, Status::Missing);
    assert_eq!(found[0].detail, "the table does not parse");
}

#[test]
fn it_is_not_a_check_of_apply() {
    let (report, _) = examine(SdlFinding::Installs(vec![install(
        "native",
        SdlResult::NoCopy {
            tried: vec!["libSDL3.so.0: not found".to_owned()],
        },
    )]));

    assert!(checks(&report, Feature::Apply).is_empty());
}

#[test]
fn enumeration_inside_the_sandbox_that_works_is_ready() {
    let (report, _) = examine(SdlFinding::Installs(vec![install(
        "Flatpak",
        SdlResult::InSandbox {
            app_id: "io.github.ryubing.Ryujinx".to_owned(),
        },
    )]));

    let found = checks(&report, Feature::Launch);
    assert_eq!(found[0].status, Status::Ready);
    assert!(found[0].detail.contains("sandbox"), "{found:?}");
}

#[test]
fn only_the_hosts_copy_loading_is_a_warning_that_does_not_stop_launch() {
    let (report, _) = examine(SdlFinding::Installs(vec![install(
        "tarball",
        SdlResult::HostCopy {
            library: "/usr/lib/libSDL3.so.0".to_owned(),
            own_failed: vec!["/opt/publish/libSDL3.so: wrong ELF class".to_owned()],
        },
    )]));

    let found = checks(&report, Feature::Pads);
    assert_eq!(found[0].status, Status::Warning);
    assert!(
        found[0].detail.contains("/usr/lib/libSDL3.so.0"),
        "{found:?}"
    );
    assert!(
        found[0]
            .messages
            .iter()
            .any(|m| m.contains("wrong ELF class"))
    );
    assert!(found[0].fix.is_some());
    assert!(matches!(
        report.gate(Feature::Launch, Targets::One("eden")),
        Gate::Go { .. }
    ));
}

#[test]
fn an_sdl2_emulator_read_with_sdl3_says_so() {
    let mut sdl2 = install(
        "AppImage",
        SdlResult::HostCopy {
            library: "/usr/lib/libSDL3.so.0".to_owned(),
            own_failed: Vec::new(),
        },
    );
    sdl2.emulator_sdl_major = 2;
    let (report, _) = examine(SdlFinding::Installs(vec![sdl2]));

    let found = checks(&report, Feature::Pads);

    assert!(found[0].detail.contains("SDL2"), "{found:?}");
}

#[test]
fn no_copy_that_loads_is_missing_for_launch_and_pads_and_never_stops_apply() {
    let (report, _) = examine(SdlFinding::Installs(vec![install(
        "native",
        SdlResult::NoCopy {
            tried: vec![
                "/usr/lib/libSDL3.so.0: not found".to_owned(),
                "libSDL3.so: not found".to_owned(),
            ],
        },
    )]));

    for feature in [Feature::Launch, Feature::Pads] {
        let found = checks(&report, feature);
        assert_eq!(found[0].status, Status::Missing, "{feature:?}");
        assert_eq!(found[0].messages.len(), 2, "every path tried: {found:?}");
    }
    assert!(matches!(
        report.gate(Feature::Launch, Targets::One("eden")),
        Gate::Stop { .. }
    ));
    assert!(matches!(
        report.gate(Feature::Apply, Targets::All),
        Gate::Go { .. }
    ));
    assert!(matches!(
        report.admission("eden"),
        emukeep_core::apply::Admission::Go { .. }
    ));
    assert!(!report.is_ready());
}

#[test]
fn the_worst_install_decides_when_a_target_has_several() {
    let (report, _) = examine(SdlFinding::Installs(vec![
        install(
            "Flatpak",
            SdlResult::OwnCopy {
                library: "/app/lib/libSDL3.so.0".to_owned(),
            },
        ),
        install(
            "native",
            SdlResult::HostCopy {
                library: "/usr/lib/libSDL3.so.0".to_owned(),
                own_failed: Vec::new(),
            },
        ),
    ]));

    let found = checks(&report, Feature::Launch);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].status, Status::Warning);
    assert!(found[0].detail.contains("Flatpak"), "{found:?}");
    assert!(found[0].detail.contains("native"), "{found:?}");
}

#[test]
fn a_target_that_reads_no_input_through_sdl_or_a_check_not_run_has_no_check() {
    for finding in [SdlFinding::NotApplicable, SdlFinding::NotChecked] {
        let (report, _) = examine(finding);

        assert!(checks(&report, Feature::Launch).is_empty());
        assert!(checks(&report, Feature::Pads).is_empty());
    }
}

#[test]
fn each_target_of_the_intent_is_asked_once() {
    let (_, asked) = examine(own());

    assert_eq!(asked, ["eden"]);
}

#[test]
fn with_a_layout_for_a_target_that_needs_a_pad_id_it_is_a_warning_of_apply_that_never_stops_it() {
    let fixture = Fixture {
        home: Home::from_fixture("eden-native"),
        processes: Box::new(support::contract::FakeProcesses::default()),
    };
    fixture.intent_file("emulators/eden.toml", INI);
    fixture.intent_file("emukeep.toml", "[layout.switch]\n");
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let registry = AdapterRegistry::on(host);

    let report = fixture.examine_sdl(&registry, &|_, _| {
        SdlFinding::Installs(vec![install(
            "native",
            SdlResult::NoCopy {
                tried: vec!["libSDL3.so.0: not found".to_owned()],
            },
        )])
    });

    let found = checks(&report, Feature::Apply);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].status, Status::Warning);
    assert!(
        found[0].detail.contains("layout of eden is skipped"),
        "{:?}",
        found[0]
    );
    assert!(matches!(
        report.gate(Feature::Apply, Targets::Each),
        Gate::Go { .. }
    ));
}
