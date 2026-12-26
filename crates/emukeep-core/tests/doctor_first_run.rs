//! What `doctor` says of a target that is installed and was never run, which `apply` starts once.

mod support;

use emukeep_core::apply::Admission;
use emukeep_core::doctor::{Check, Feature, Report, Status, Usage};
use support::doctor::Tools;
use support::first_run::{never_run, registry};

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nuse_vsync = 2\n";
const PPSSPP: &str = "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/ppsspp.ini\", format = \"ini\" }\n\
                      [\"ppsspp.ini\".Graphics]\nVSync = true\n";

fn examine(home: &str, name: &str, toml: &str, gamescope: Result<(), String>) -> Report {
    let fixture = never_run(home, name, toml);
    let tools = Tools {
        gamescope,
        ..Tools::default()
    };
    fixture.examine_update(&registry(&fixture), &tools)
}

fn apply_checks(report: &Report) -> &[Check] {
    match report.usage(Feature::Apply) {
        Usage::Used(checks) => checks,
        other => panic!("apply is used: {other:?}"),
    }
}

fn check<'a>(report: &'a Report, name: &str) -> &'a Check {
    apply_checks(report)
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check {name}: {:?}", apply_checks(report)))
}

#[test]
fn a_missing_config_a_first_run_would_create_is_a_warning() {
    let report = examine("eden-never-run", "eden", EDEN, Ok(()));

    let files = check(&report, "files of eden");
    assert_eq!(files.status, Status::Warning, "{files:?}");
    assert!(
        files.detail.contains("apply will start eden once"),
        "{files:?}"
    );
    assert!(matches!(report.admission("eden"), Admission::Go { .. }));
}

#[test]
fn without_gamescope_it_stays_missing_and_the_machine_is_warned() {
    let report = examine(
        "eden-never-run",
        "eden",
        EDEN,
        Err("gamescope cannot be run: not found".to_owned()),
    );

    let files = check(&report, "files of eden");
    assert_eq!(files.status, Status::Missing, "{files:?}");
    assert!(
        files.detail.contains("gamescope cannot be run"),
        "{files:?}"
    );
    assert!(
        files
            .fix
            .as_deref()
            .expect("a fix")
            .contains("start eden once"),
        "{files:?}"
    );
    let machine = check(&report, "gamescope for a first run");
    assert_eq!(machine.status, Status::Warning);
    assert_eq!(machine.target, None);
}

#[test]
fn a_generic_target_without_a_first_run_stays_missing_and_one_with_it_is_a_warning() {
    let bare = examine("eden-never-run", "ppsspp", PPSSPP, Ok(()));
    assert_eq!(check(&bare, "files of ppsspp").status, Status::Missing);

    let declared = examine(
        "eden-never-run",
        "ppsspp",
        &format!("first_run = {{ command = [\"~/ppsspp\"] }}\n{PPSSPP}"),
        Ok(()),
    );
    assert_eq!(check(&declared, "files of ppsspp").status, Status::Warning);
}

#[test]
fn a_ryubing_that_runs_with_no_display_needs_no_gamescope() {
    let report = examine(
        "ryubing-never-run",
        "ryubing",
        "[\"Config.json\"]\nshow_console = true\n",
        Err("gamescope cannot be run: not found".to_owned()),
    );

    assert_eq!(check(&report, "files of ryubing").status, Status::Warning);
    assert!(
        !apply_checks(&report)
            .iter()
            .any(|c| c.name == "gamescope for a first run")
    );
}

#[test]
fn a_hotkey_set_alone_is_said_to_start_a_target_that_was_never_run() {
    let fixture = never_run("pcsx2-never-run", "pcsx2", "");
    fixture.intent_file("emukeep.toml", "[hotkeys]\n");
    let report = fixture.examine_update(&registry(&fixture), &Tools::default());

    let files = check(&report, "files of pcsx2");
    assert_eq!(files.status, Status::Warning, "{files:?}");
}

#[test]
fn every_emulator_never_run_is_admitted_to_apply() {
    for (name, home, toml) in [
        (
            "cemu",
            "cemu-never-run",
            "[\"settings.xml\".content]\nfullscreen = true\n",
        ),
        (
            "dolphin",
            "dolphin-never-run",
            "[\"Dolphin.ini\".Core]\nCPUThread = true\n",
        ),
        (
            "azahar",
            "azahar-never-run",
            "[\"qt-config.ini\".Renderer]\nresolution_factor = 2\n",
        ),
        ("eden", "eden-never-run", EDEN),
        (
            "ryubing",
            "ryubing-never-run",
            "[\"Config.json\"]\nshow_console = true\n",
        ),
        (
            "pcsx2",
            "pcsx2-never-run",
            "[\"PCSX2.ini\".EmuCore]\nEnableFastBoot = true\n",
        ),
        (
            "duckstation",
            "duckstation-never-run",
            "[\"settings.ini\".GPU]\nResolutionScale = 2\n",
        ),
        (
            "retroarch",
            "retroarch-never-run",
            "[\"retroarch.cfg\"]\nvideo_smooth = \"false\"\n",
        ),
    ] {
        let report = examine(home, name, toml, Ok(()));

        assert!(
            matches!(report.admission(name), Admission::Go { .. }),
            "{name}: {:?}",
            report.admission(name)
        );
    }
}
