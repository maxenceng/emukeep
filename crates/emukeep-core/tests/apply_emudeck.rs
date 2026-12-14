//! `apply` on the EmuDeck target: a mirrored key written to both files in one save, a key with no
//! twin written alone with a warning, and the app running refusing the target.

mod support;

use std::fs;

use emukeep_core::adapters::{AdapterRegistry, OpenFile};
use emukeep_core::apply::{Change, Report, Status};
use emukeep_core::intent::NativeKey;
use support::apply::{Flags, run, run_admitted};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, snapshot};
use support::homes::Home;
use support::hooks::{Forgetting, Hooking, unsavable};

const JSON: &str = ".config/EmuDeck/settings.json";
const SH: &str = ".config/EmuDeck/settings.sh";

/// The EmuDeck fixture home with `emukeep_toml` as the intent.
fn emudeck(emukeep_toml: &str) -> Fixture {
    let fixture = Fixture {
        home: Home::from_fixture("emudeck"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emukeep.toml", emukeep_toml);
    fixture
}

fn apply(fixture: &Fixture, flags: Flags) -> Report {
    run(
        fixture,
        &AdapterRegistry::new(fixture.home.path()),
        &[],
        flags,
    )
}

const AUTOMAP_ON: &str = "[frontend.emudeck.\"settings.json\".automap]\ndolphin = true\n";

#[test]
fn a_mirrored_key_is_written_to_both_files_in_the_same_run() {
    let fixture = emudeck(AUTOMAP_ON);
    let (json, sh) = (fixture.home.read(JSON), fixture.home.read(SH));

    let report = apply(&fixture, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert!(outcome.warnings.is_empty(), "{outcome:?}");
    assert_eq!(
        fixture.home.read(JSON),
        json.replace("\"dolphin\": false", "\"dolphin\": true")
    );
    assert_eq!(
        fixture.home.read(SH),
        sh.replace("autoMapDolphin=false", "autoMapDolphin=true")
    );
    let changed: Vec<_> = outcome
        .changes
        .iter()
        .map(|change| match change {
            Change::Keys { path, keys } => (
                path.strip_prefix(fixture.home.path()).unwrap().to_owned(),
                keys.clone(),
            ),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        changed,
        [
            (
                std::path::PathBuf::from(JSON),
                vec!["settings.json › automap › dolphin".to_owned()]
            ),
            (
                std::path::PathBuf::from(SH),
                vec!["settings.sh › autoMapDolphin".to_owned()]
            ),
        ]
    );
}

#[test]
fn a_second_run_changes_nothing_and_a_file_that_drifted_from_its_twin_is_set_right() {
    let fixture = emudeck(AUTOMAP_ON);
    apply(&fixture, Flags::default());
    assert_eq!(
        apply(&fixture, Flags::default()).targets[0].status,
        Status::Unchanged
    );
    // The app was reconfigured to something else in the script only.
    let sh = fixture.home.read(SH);
    fs::write(
        fixture.home.path().join(SH),
        sh.replace("autoMapDolphin=true", "autoMapDolphin=false"),
    )
    .expect("drift the script");
    let json = fixture.home.read(JSON);

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(fixture.home.read(SH), sh);
    assert_eq!(fixture.home.read(JSON), json, "the json already held it");
}

#[test]
fn a_json_key_with_no_twin_is_written_alone_and_the_run_warns_the_launchers_will_not_see_it() {
    let fixture = emudeck("[frontend.emudeck.\"settings.json\"]\nautosave = true\n");
    let (json, sh) = (fixture.home.read(JSON), fixture.home.read(SH));

    let report = apply(&fixture, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(
        outcome.warnings,
        [
            "settings.json › autosave has no copy in settings.sh that emukeep knows of: EmuDeck's launchers will not see it until EmuDeck applies its settings again"
        ]
    );
    assert_eq!(
        fixture.home.read(JSON),
        json.replace("\"autosave\": false", "\"autosave\": true")
    );
    assert_eq!(fixture.home.read(SH), sh, "the script is left alone");
}

#[test]
fn a_key_of_settings_sh_is_written_to_it_alone_with_no_warning() {
    let fixture = emudeck("[frontend.emudeck.\"settings.sh\"]\nautoMapCemu = true\n");
    let json = fixture.home.read(JSON);

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(report.targets[0].warnings.is_empty());
    assert!(fixture.home.read(SH).contains("autoMapCemu=true"));
    assert_eq!(fixture.home.read(JSON), json);
}

#[test]
fn a_dry_run_lists_both_files_and_writes_neither() {
    let fixture = emudeck(AUTOMAP_ON);
    let before = snapshot(fixture.home.path());

    let report = apply(
        &fixture,
        Flags {
            dry_run: true,
            ..Flags::default()
        },
    );

    assert_eq!(report.targets[0].status, Status::Written);
    assert_eq!(report.targets[0].changes.len(), 2);
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn the_app_running_refuses_the_target_even_with_force() {
    let mut fixture = emudeck(AUTOMAP_ON);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["emudeck"],
        flatpak: vec![],
    });
    let before = snapshot(fixture.home.path());

    for force in [false, true] {
        let report = apply(
            &fixture,
            Flags {
                force,
                ..Flags::default()
            },
        );

        let outcome = &report.targets[0];
        assert_eq!(outcome.status, Status::Refused, "{report:?}");
        assert_eq!(
            outcome.reason.as_deref(),
            Some(
                "emudeck is running: close it first, as it would overwrite what apply writes when it exits"
            )
        );
        assert_eq!(snapshot(fixture.home.path()), before);
    }
}

#[test]
fn a_save_of_the_twin_that_fails_puts_the_json_back() {
    let fixture = emudeck(AUTOMAP_ON);
    let before = (fixture.home.read(JSON), fixture.home.read(SH));
    let config = fixture.home.path().join(".config/EmuDeck/settings.json");
    let source = Hooking::new(
        AdapterRegistry::new(fixture.home.path()),
        move |file, open| {
            if file == "settings.sh" {
                unsavable(open, &config)
            } else {
                open
            }
        },
    );

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("restored"))
    );
    assert_eq!(
        (fixture.home.read(JSON), fixture.home.read(SH)),
        before,
        "the json was saved first and is put back"
    );
}

#[test]
fn a_twin_that_does_not_read_back_fails_and_puts_both_files_back() {
    let fixture = emudeck(AUTOMAP_ON);
    let before = (fixture.home.read(JSON), fixture.home.read(SH));
    let source = Hooking::new(AdapterRegistry::new(fixture.home.path()), |file, open| {
        if file == "settings.sh" && open.original.contains("autoMapDolphin=true") {
            OpenFile {
                codec: Box::new(Forgetting {
                    inner: open.codec,
                    key: NativeKey::new("settings.sh", None, "autoMapDolphin"),
                }),
                ..open
            }
        } else {
            open
        }
    });

    let report = run_admitted(&fixture, &source, Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Failed, "{report:?}");
    assert!(
        outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("autoMapDolphin") && r.contains("restored")),
        "{outcome:?}"
    );
    assert_eq!((fixture.home.read(JSON), fixture.home.read(SH)), before);
}

#[test]
fn a_target_with_no_settings_json_is_skipped_as_not_installed() {
    let fixture = emudeck(AUTOMAP_ON);
    fs::remove_file(fixture.home.path().join(JSON)).expect("remove the json");

    let report = apply(&fixture, Flags::default());

    assert_eq!(report.targets[0].status, Status::Skipped, "{report:?}");
}
