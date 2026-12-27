//! `doctor` on fixture homes: what it reports per feature, and that it changes nothing.

mod support;

use emukeep_core::adapters::InstallKind;
use emukeep_core::apply::Admission;
use emukeep_core::doctor::{Feature, Gate, Status, Targets, Usage};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, Unlistable, WithEden, eden_install, snapshot};

#[test]
fn no_intent_dir_is_missing_with_the_locate_message() {
    let fixture = Fixture::new();

    let report = fixture.examine();

    assert!(!report.is_ready());
    let intent = report.intent();
    assert_eq!(intent.status, Status::Missing);
    assert_eq!(
        intent.detail,
        format!(
            "the intent dir {} (from HOME) does not exist",
            fixture.intent_dir().display()
        )
    );
    assert_eq!(report.usage(Feature::Apply), &Usage::NotKnown);
}

const RPCS3: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
                     [process]\nname = \"rpcs3\"\n";

#[test]
fn an_intent_that_does_not_load_is_missing_with_the_loader_messages() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/nowhere.toml", "x = 1\n");

    let report = fixture.examine();

    assert!(!report.is_ready());
    assert_eq!(report.intent().status, Status::Missing);
    assert_eq!(
        report.intent().messages,
        vec![
            "emulators/nowhere.toml:1: no named adapter is `nowhere`: rename the file to a known \
             emulator, or declare its files in [paths] for the generic file adapter"
        ]
    );
}

#[test]
fn each_target_reports_its_install_kind_and_version() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    let install = check(&report, "install of rpcs3");
    assert_eq!(install.status, Status::Ready);
    assert_eq!(install.detail, "declared, version unknown");
    assert!(report.is_ready());
}

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n";

#[test]
fn a_target_with_no_install_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    let install = check(&report, "install of eden");
    assert_eq!(install.status, Status::Missing);
    assert_eq!(install.detail, "no install was found");
    assert!(!report.is_ready());
}

#[test]
fn an_install_shows_its_kind_and_version_as_the_target_writes_it() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![eden_install(InstallKind::Flatpak, "v0.0.4-rc3")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    assert_eq!(
        check(&report, "install of eden").detail,
        "Flatpak, version 0.0.4-rc3"
    );
}

#[test]
fn an_entry_with_no_translation_at_the_install_version_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![eden_install(InstallKind::Flatpak, "0.3.0")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    let translations = check(&report, "translations of eden");
    assert_eq!(translations.status, Status::Missing);
    assert_eq!(
        translations.detail,
        "qt-config.ini › Renderer › resolution_setup = \"2x\" has no translation at version 0.3.0"
    );
    assert!(!report.is_ready());
}

#[test]
fn entries_translated_at_the_install_version_are_ready() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![eden_install(InstallKind::Flatpak, "0.1.0")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    let translations = check(&report, "translations of eden");
    assert_eq!(translations.status, Status::Ready);
    assert!(report.is_ready());
}

#[test]
fn a_name_the_table_does_not_hold_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/eden.toml",
        "[\"qt-config.ini\".Renderer]\nresolution_setup = \"9x\"\n",
    );
    let installs = vec![eden_install(InstallKind::Flatpak, "0.1.0")];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    let translations = check(&report, "translations of eden");
    assert_eq!(translations.status, Status::Missing);
    assert!(
        translations
            .detail
            .contains("`9x` is not a value at version 0.1.0"),
        "{}",
        translations.detail
    );
}

#[test]
fn a_target_with_no_version_scheme_has_no_translation_check() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is used");
    };
    assert!(checks.iter().all(|c| !c.name.starts_with("translations")));
}

#[test]
fn a_running_target_is_a_warning_and_the_report_is_still_ready() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["bash", "rpcs3"],
        flatpak: vec![],
    });

    let report = fixture.examine();

    let running = check(&report, "rpcs3 not running");
    assert_eq!(running.status, Status::Warning);
    assert_eq!(running.detail, "rpcs3 is running");
    assert!(report.is_ready());
}

#[test]
fn a_target_that_does_not_run_is_ready() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    assert_eq!(check(&report, "rpcs3 not running").status, Status::Ready);
}

#[test]
fn a_run_state_that_cannot_be_known_is_a_warning() {
    // PPSSPP is a generic target: nothing says what it runs as unless the intent does.
    let undeclared = Fixture::new();
    undeclared.intent_file(
        "emulators/ppsspp.toml",
        "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/ppsspp.ini\", format = \"ini\" }\n",
    );
    let mut unlistable = Fixture::new();
    unlistable.intent_file("emulators/rpcs3.toml", RPCS3);
    unlistable.processes = Box::new(Unlistable);

    for (fixture, name) in [(undeclared, "ppsspp"), (unlistable, "rpcs3")] {
        let report = fixture.examine();
        assert_eq!(
            check(&report, &format!("{name} not running")).status,
            Status::Warning
        );
    }
}

const RPCS3_WRITES: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
                            [process]\nname = \"rpcs3\"\n[\"config.yml\".Video]\nRenderer = \"Vulkan\"\n";

#[test]
fn a_file_an_entry_writes_that_is_not_there_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &RPCS3_WRITES.replace("~/.config/rpcs3/", "~/.config/rpcs3-moved/"),
    );

    let report = fixture.examine();

    let install = check(&report, "install of rpcs3");
    assert_eq!(install.status, Status::Ready, "a declared install is found");
    let files = check(&report, "files of rpcs3");
    assert_eq!(files.status, Status::Missing);
    let moved = fixture.home.path().join(".config/rpcs3-moved/config.yml");
    assert_eq!(
        files.detail,
        format!(
            "config.yml is not at {}; a first run is not supported for this target",
            moved.display()
        )
    );
    assert_eq!(files.target.as_deref(), Some("rpcs3"));
    assert!(!report.is_ready());
}

#[test]
fn a_file_an_entry_writes_that_is_there_is_ready() {
    let fixture = Fixture::new();
    // The rpcs3 fixture home has its config.yml.
    fixture.intent_file("emulators/rpcs3.toml", RPCS3_WRITES);

    let report = fixture.examine();

    assert_eq!(check(&report, "files of rpcs3").status, Status::Ready);
    assert!(report.is_ready());
}

#[test]
fn a_relative_file_path_is_missing_rather_than_read_from_the_working_dir() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &RPCS3_WRITES.replace("~/.config/rpcs3/config.yml", "config.yml"),
    );

    let report = fixture.examine();

    let files = check(&report, "files of rpcs3");
    assert_eq!(files.status, Status::Missing);
    assert!(
        files.detail.contains("which is relative"),
        "{}",
        files.detail
    );
}

#[test]
fn two_installs_at_one_version_name_each_gap_once() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    let installs = vec![
        eden_install(InstallKind::Flatpak, "0.3.0"),
        eden_install(InstallKind::AppImage, "0.3.0"),
    ];

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), installs));

    assert_eq!(
        check(&report, "translations of eden").detail,
        "qt-config.ini › Renderer › resolution_setup = \"2x\" has no translation at version 0.3.0"
    );
}

#[test]
fn doctor_changes_nothing_in_the_home() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.intent_file("emulators/eden.toml", EDEN);
    let eden = WithEden::new(
        fixture.home.path(),
        vec![eden_install(InstallKind::Flatpak, "0.3.0")],
    );
    let before = snapshot(fixture.home.path());

    fixture.examine();
    fixture.examine_with(&eden);

    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn features_the_intent_does_not_use_are_not_used_and_do_not_fail_it() {
    let fixture = Fixture::new();
    fixture.intent_file("emukeep.toml", "");

    let report = fixture.examine();

    // `pads` is about the machine's pads, so it reports what can undo its fixes with no target.
    for feature in Feature::ALL.into_iter().filter(|f| *f != Feature::Pads) {
        assert_eq!(
            report.usage(feature),
            &Usage::NotUsed,
            "{}",
            feature.label()
        );
    }
    assert!(report.is_ready());
}

#[test]
fn the_gate_stops_a_feature_on_its_missing_checks() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    let Gate::Stop { missing } = report.gate(Feature::Apply, Targets::All) else {
        panic!("apply goes on with no install of eden");
    };
    let names: Vec<_> = missing.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["install of eden"]);
}

#[test]
fn the_gate_lets_a_feature_go_on_with_its_warnings() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });

    let report = fixture.examine();

    let Gate::Go { warnings, intent } = report.gate(Feature::Apply, Targets::All) else {
        panic!("apply stops on a warning");
    };
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].name, "rpcs3 not running");
    assert!(intent.targets().contains_key("rpcs3"));
}

#[test]
fn the_gate_of_one_target_is_not_stopped_by_another_target() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    assert!(matches!(
        report.gate(Feature::Launch, Targets::One("rpcs3")),
        Gate::Go { .. }
    ));
    for targets in [Targets::One("eden"), Targets::All] {
        let Gate::Stop { missing } = report.gate(Feature::Launch, targets) else {
            panic!("{targets:?} goes on with no install of eden");
        };
        let names: Vec<_> = missing.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["install of eden"]);
    }
}

#[test]
fn the_launch_gate_carries_the_intent_with_what_is_missing() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    let eden = report.launch_gate("eden");
    let names: Vec<_> = eden.missing.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["install of eden"]);
    assert!(
        eden.intent
            .is_some_and(|intent| intent.targets().contains_key("eden"))
    );
    let rpcs3 = report.launch_gate("rpcs3");
    assert!(rpcs3.missing.is_empty(), "{:?}", rpcs3.missing);
    assert!(rpcs3.intent.is_some());
}

#[test]
fn a_command_that_gates_each_target_itself_is_stopped_only_by_checks_of_no_target() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    // The missing install of eden is the command's to read, target by target.
    assert!(matches!(
        report.gate(Feature::Apply, Targets::Each),
        Gate::Go { .. }
    ));
    assert!(matches!(
        report.gate(Feature::Apply, Targets::One("eden")),
        Gate::Stop { .. }
    ));
    let no_intent = Fixture::new().examine();
    assert!(matches!(
        no_intent.gate(Feature::Apply, Targets::Each),
        Gate::Stop { .. }
    ));
}

#[test]
fn a_report_admits_a_target_to_apply_with_the_checks_that_concern_it() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });

    let report = fixture.examine_with(&WithEden::new(fixture.home.path(), vec![]));

    assert_eq!(
        report.admission("eden"),
        Admission::Stop {
            missing: vec![
                "install of eden: no install was found (fix: install eden, or start it once so it writes its config)"
                    .to_owned()
            ]
        }
    );
    assert_eq!(
        report.admission("rpcs3"),
        Admission::Go {
            warnings: vec![
                "rpcs3 not running: rpcs3 is running (fix: close rpcs3 before apply, which never writes a running target)"
                    .to_owned()
            ]
        }
    );
}

#[test]
fn the_checks_of_the_targets_are_listed_under_each_feature_that_writes_them() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", RPCS3);

    let report = fixture.examine();

    let apply = report.usage(Feature::Apply);
    assert!(matches!(apply, Usage::Used(_)), "{apply:?}");
    assert_eq!(report.usage(Feature::Launch), apply);
    let (Usage::Used(apply), Usage::Used(pads)) = (apply, report.usage(Feature::Pads)) else {
        panic!("pads is not used: {:?}", report.usage(Feature::Pads));
    };
    // `pads` has them all, and then what is about the machine and no target.
    assert_eq!(&pads[..apply.len()], apply.as_slice());
    assert!(
        pads[apply.len()..]
            .iter()
            .all(|check| check.target.is_none())
    );
    assert_eq!(report.usage(Feature::Update), &Usage::NotUsed);
}

#[test]
fn the_gate_stops_every_feature_when_the_intent_does_not_load() {
    let fixture = Fixture::new();

    let report = fixture.examine();

    for feature in Feature::ALL {
        let Gate::Stop { missing } = report.gate(feature, Targets::All) else {
            panic!("{} goes on without an intent", feature.label());
        };
        assert_eq!(missing, [report.intent()]);
    }
}

fn check<'a>(
    report: &'a emukeep_core::doctor::Report,
    name: &str,
) -> &'a emukeep_core::doctor::Check {
    let Usage::Used(checks) = report.usage(Feature::Apply) else {
        panic!("apply is not used: {:?}", report.usage(Feature::Apply));
    };
    checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {checks:#?}"))
}
