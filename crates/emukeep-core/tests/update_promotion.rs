//! `emukeep update`, step by step, on fixture folders and fake steps: what each verdict of
//! `check-update` does, the backup before a promotion, what a failure puts back, the record, the
//! notifications, and what one emulator's failure does to the others.

mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::Installation;
use emukeep_core::notify::{Notify, Urgency};
use emukeep_core::update::{
    self, Backup, Builds, Candidate, Followed, HandledFlatpaks, Installed, InstalledApp, Obtained,
    Outcome, Promotable, Report, Store, UpdateRequest, UpdateSteps,
};
use support::flatpak::FakeFlatpak;

/// 2026-12-24 10:00:00 UTC.
const NOW: u64 = 1_798_106_400;
const COMMIT_OLD: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const COMMIT_NEW: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// A fixture home, with a program install of `cemu` and a Flatpak `eden`.
struct Rig {
    home: tempfile::TempDir,
    store: Store,
    /// What each step answers, by emulator.
    verdicts: RefCell<BTreeMap<String, Report>>,
    apply_fails: RefCell<Vec<String>>,
    running: RefCell<Vec<String>>,
    frontend: RefCell<Option<String>>,
    unreachable: RefCell<Vec<String>>,
    applied: RefCell<Vec<String>>,
    /// What apply finds in the config when it runs.
    config_seen: RefCell<Vec<Vec<u8>>>,
    candidate_tag: RefCell<String>,
    older: RefCell<bool>,
    interrupt_at_apply: RefCell<bool>,
    interrupt_at_probe: RefCell<bool>,
    /// Whether the installed build's version cannot be read.
    version_unreadable: RefCell<bool>,
    interrupted: RefCell<bool>,
    notes: RefCell<Vec<(Urgency, String, String)>>,
}

impl Rig {
    fn new() -> Self {
        let home = tempfile::tempdir().expect("home");
        let apps = home.path().join("Applications");
        fs::create_dir_all(&apps).expect("apps");
        fs::write(apps.join("Cemu.AppImage"), b"cemu 2.6").expect("installed");
        let cache = home.path().join("cache");
        fs::create_dir_all(&cache).expect("cache");
        fs::write(cache.join("Cemu-2.7-x86_64.AppImage"), b"cemu 2.7").expect("candidate");
        fs::create_dir_all(home.path().join("config")).expect("config");
        fs::write(
            home.path().join("config/settings.xml"),
            b"<fullscreen>true</fullscreen>",
        )
        .expect("config");
        fs::create_dir_all(home.path().join("graphicPacks/pack")).expect("pack");
        fs::write(home.path().join("graphicPacks/pack/rules.txt"), b"mine").expect("pack");
        let store = Store::at(&home.path().join("state"));
        Self {
            home,
            store,
            verdicts: RefCell::default(),
            apply_fails: RefCell::default(),
            running: RefCell::default(),
            frontend: RefCell::default(),
            unreachable: RefCell::default(),
            applied: RefCell::default(),
            config_seen: RefCell::default(),
            candidate_tag: RefCell::new("v2.7".to_owned()),
            older: RefCell::new(false),
            interrupt_at_apply: RefCell::new(false),
            interrupt_at_probe: RefCell::new(false),
            version_unreadable: RefCell::new(false),
            interrupted: RefCell::new(false),
            notes: RefCell::default(),
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.home.path().join(relative)
    }

    fn installed(&self) -> Vec<u8> {
        fs::read(self.path("Applications/Cemu.AppImage")).expect("installed")
    }

    fn config(&self) -> Vec<u8> {
        fs::read(self.path("config/settings.xml")).expect("config")
    }

    fn verdict(&self, emulator: &str, report: Report) {
        self.verdicts
            .borrow_mut()
            .insert(emulator.to_owned(), report);
    }

    fn run(&self, emulators: &[&str], flatpak: &FakeFlatpak) -> update::UpdateReport {
        self.run_with(emulators, flatpak, false, false)
    }

    fn run_with(
        &self,
        emulators: &[&str],
        flatpak: &FakeFlatpak,
        accept_inconclusive: bool,
        allow_downgrade: bool,
    ) -> update::UpdateReport {
        let named: Vec<String> = emulators.iter().map(|name| (*name).to_owned()).collect();
        let interrupted = || *self.interrupted.borrow();
        update::update_all(
            &UpdateRequest {
                emulators: &named,
                accept_inconclusive,
                allow_downgrade,
                now: NOW,
            },
            &update::UpdateMachine {
                steps: self,
                store: &self.store,
                flatpak,
                notify: self,
                interrupted: &interrupted,
            },
        )
    }
}

fn intact(emulator: &str) -> Report {
    Report::judged(emulator, Builds::new("2.6", "2.7", "a release"), Vec::new())
}

impl UpdateSteps for Rig {
    fn every_target(&self) -> Vec<String> {
        vec!["cemu".to_owned(), "eden".to_owned(), "rpcs3".to_owned()]
    }

    fn frontend_running(&self) -> Option<String> {
        self.frontend.borrow().clone()
    }

    fn running(&self, emulator: &str) -> Option<String> {
        self.running
            .borrow()
            .iter()
            .any(|name| name == emulator)
            .then(|| format!("{emulator} is running"))
    }

    fn handled_flatpaks(&self) -> HandledFlatpaks {
        HandledFlatpaks::default()
    }

    fn followed(&self, emulator: &str) -> Result<Followed, String> {
        let files = vec![
            self.path("config/settings.xml"),
            self.path("config/game.xml"),
        ];
        match emulator {
            "cemu" => Ok(Followed {
                promotable: Promotable::Program {
                    path: self.path("Applications/Cemu.AppImage"),
                },
                version: (!*self.version_unreadable.borrow()).then(|| "2.6".to_owned()),
                files,
                folders: vec![self.path("graphicPacks/pack")],
            }),
            "eden" => Ok(Followed {
                promotable: Promotable::Flatpak {
                    installation: Installation::System,
                    app_ref: "app/dev.eden_emu.eden/x86_64/stable".to_owned(),
                    installed_commit: COMMIT_OLD.to_owned(),
                },
                version: Some("0.1.0".to_owned()),
                files,
                folders: vec![self.path("graphicPacks/pack")],
            }),
            _ => Err(format!(
                "{emulator} is a generic target, which emukeep does not update"
            )),
        }
    }

    fn admitted(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn obtain(&self, emulator: &str) -> Result<Obtained, Box<Report>> {
        if self
            .unreachable
            .borrow()
            .iter()
            .any(|name| name == emulator)
        {
            return Err(Box::new(Report::inconclusive(
                emulator,
                "no candidate: api.github.com could not be reached",
            )));
        }
        Ok(Obtained::kept(match emulator {
            "eden" => Candidate {
                path: self.path("cache/eden-checkout"),
                source: format!("Flathub commit {COMMIT_NEW}"),
                tag: None,
                commit: Some(COMMIT_NEW.to_owned()),
                installation: Some(Installation::System),
            },
            _ => Candidate {
                path: self.path("cache/Cemu-2.7-x86_64.AppImage"),
                source: "GitHub release v2.7 of cemu-project/Cemu, verified by the sha256 the release publishes"
                    .to_owned(),
                tag: Some(self.candidate_tag.borrow().clone()),
                commit: None,
                installation: None,
            },
        }))
    }

    fn candidate_version(&self, _: &str, candidate: &Candidate) -> update::Age {
        let version = candidate.tag.clone().map_or_else(
            || "0.2.0".to_owned(),
            |tag| tag.trim_start_matches('v').to_owned(),
        );
        if *self.older.borrow() {
            update::Age::Older(version)
        } else {
            update::Age::Newer(Some(version))
        }
    }

    fn probe(&self, emulator: &str, _: &Candidate) -> Report {
        if *self.interrupt_at_probe.borrow() {
            *self.interrupted.borrow_mut() = true;
            return Report::inconclusive(
                emulator,
                "the probe was interrupted and the build was killed",
            );
        }
        self.verdicts
            .borrow()
            .get(emulator)
            .cloned()
            .unwrap_or_else(|| intact(emulator))
    }

    fn apply(&self, emulator: &str) -> Result<Vec<String>, String> {
        self.applied.borrow_mut().push(emulator.to_owned());
        self.config_seen.borrow_mut().push(self.config());
        fs::write(
            self.path("config/settings.xml"),
            b"<fullscreen>applied</fullscreen>",
        )
        .expect("apply writes");
        fs::write(self.path("graphicPacks/pack/rules.txt"), b"placed").expect("apply places");
        if *self.interrupt_at_apply.borrow() {
            *self.interrupted.borrow_mut() = true;
        }
        if self
            .apply_fails
            .borrow()
            .iter()
            .any(|name| name == emulator)
        {
            return Err(format!("{emulator}: settings.xml could not be read back"));
        }
        Ok(vec![format!("{emulator}: written")])
    }
}

impl Notify for Rig {
    fn notify(&self, urgency: Urgency, title: &str, body: &str) {
        self.notes
            .borrow_mut()
            .push((urgency, title.to_owned(), body.to_owned()));
    }
}

fn outcome<'a>(report: &'a update::UpdateReport, emulator: &str) -> &'a Outcome {
    &report
        .emulators
        .iter()
        .find(|done| done.emulator == emulator)
        .unwrap_or_else(|| panic!("no outcome for {emulator}: {report:?}"))
        .outcome
}

#[test]
fn an_intact_candidate_is_promoted_applied_and_recorded_after_a_backup() {
    let rig = Rig::new();

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Updated { .. }),
        "{report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.7");
    assert_eq!(*rig.applied.borrow(), ["cemu"]);
    let installed = Installed::read(&rig.store).expect("record");
    let build = installed.get("cemu").expect("recorded");
    assert_eq!(build.version, "2.7");
    assert_eq!(build.tag.as_deref(), Some("v2.7"));
    assert!(build.sha256.as_deref().is_some_and(|sha| sha.len() == 64));
    assert_eq!(build.date, "2026-12-24T10:00:00Z");
    let backup = Backup::from_version(&rig.store, "cemu", "2.6").expect("a backup from 2.6");
    assert_eq!(backup.emulator(), "cemu");
    assert_eq!(
        fs::read(rig.store.rollback("cemu").join("build")).expect("kept"),
        b"cemu 2.6"
    );
    assert_eq!(report.exit_code(), 0);
    let notes = rig.notes.borrow();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].0, Urgency::Normal);
    assert!(notes[0].2.contains("cemu"), "{notes:?}");
}

fn affected(emulator: &str) -> Report {
    use emukeep_core::intent::{NativeKey, Value};
    use emukeep_core::update::{Class, Judged};
    let key = NativeKey::new("settings.xml", Some("Graphics"), "VSync");
    Report::judged(
        emulator,
        Builds::new("2.6", "2.7", "a release"),
        vec![Judged {
            entry: support::homes::set(emulator, &key, Value::Boolean(false)),
            game: None,
            class: Class::Dropped,
        }],
    )
}

#[test]
fn an_affected_candidate_is_held_back_and_notified_with_its_keys_and_is_no_failure() {
    let rig = Rig::new();
    rig.verdict("cemu", affected("cemu"));

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    let Outcome::HeldBack(keys) = outcome(&report, "cemu") else {
        panic!("{report:?}");
    };
    assert_eq!(keys.len(), 1);
    assert!(keys[0].contains("VSync"), "{keys:?}");
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert!(rig.applied.borrow().is_empty());
    assert!(report.good(), "held back is no failure");
    assert_eq!(report.exit_code(), 0);
    let notes = rig.notes.borrow();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].2.contains("VSync"), "{notes:?}");
}

#[test]
fn an_inconclusive_candidate_is_held_back_unless_accepted() {
    let rig = Rig::new();
    rig.verdict(
        "cemu",
        Report::inconclusive("cemu", "the build never wrote its config"),
    );

    let held = rig.run(&["cemu"], &FakeFlatpak::default());
    assert!(
        matches!(outcome(&held, "cemu"), Outcome::Inconclusive(_)),
        "{held:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert!(held.good());

    let accepted = rig.run_with(&["cemu"], &FakeFlatpak::default(), true, false);
    assert!(
        matches!(outcome(&accepted, "cemu"), Outcome::Updated { .. }),
        "{accepted:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.7");
}

#[test]
fn a_refused_probe_is_no_update_and_no_failure() {
    let rig = Rig::new();
    rig.verdict("cemu", Report::refused("cemu", "the build is not cemu"));

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::NoUpdate(why) if why.contains("not cemu")),
        "{report:?}"
    );
    assert_eq!(report.exit_code(), 0);
    assert!(rig.notes.borrow().is_empty());
}

#[test]
fn a_candidate_that_is_the_installed_file_is_current_and_records_its_release() {
    let rig = Rig::new();
    fs::write(rig.path("cache/Cemu-2.7-x86_64.AppImage"), b"cemu 2.6").expect("same");
    rig.verdict("cemu", affected("cemu"));

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Current(_)),
        "{report:?}"
    );
    let installed = Installed::read(&rig.store).expect("record");
    let build = installed.get("cemu").expect("recorded");
    assert_eq!(build.tag.as_deref(), Some("v2.7"));
    assert_eq!(build.version, "2.6", "the installed build's own version");
}

#[test]
fn a_backup_is_labelled_with_the_recorded_version_and_not_the_tag_when_the_build_cannot_tell() {
    let rig = Rig::new();
    rig.run(&["cemu"], &FakeFlatpak::default());
    fs::write(rig.path("cache/Cemu-2.7-x86_64.AppImage"), b"cemu 2.8").expect("next");
    *rig.candidate_tag.borrow_mut() = "v2.8".to_owned();
    *rig.version_unreadable.borrow_mut() = true;

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    let Outcome::Updated { from, to, .. } = outcome(&report, "cemu") else {
        panic!("{report:?}");
    };
    assert_eq!((from.as_str(), to.as_str()), ("2.7", "2.8"));
    let backup = Backup::from_version(&rig.store, "cemu", "2.7").expect("a downgrade finds it");
    assert_eq!(backup.version(), "2.7");
    assert!(Backup::from_version(&rig.store, "cemu", "unknown").is_none());
}

#[test]
fn a_build_from_before_emukeep_is_recorded_unknown_until_it_is_replaced() {
    let rig = Rig::new();
    rig.verdict("cemu", affected("cemu"));

    rig.run(&["cemu"], &FakeFlatpak::default());

    let installed = Installed::read(&rig.store).expect("record");
    let build = installed.get("cemu").expect("recorded");
    assert_eq!(build.version, "unknown");
    assert!(build.sha256.is_some());
}

#[test]
fn a_failed_apply_puts_the_previous_build_and_the_config_back() {
    let rig = Rig::new();
    rig.apply_fails.borrow_mut().push("cemu".to_owned());

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    let Outcome::Failed(why) = outcome(&report, "cemu") else {
        panic!("{report:?}");
    };
    assert!(why.contains("put back"), "{why}");
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert_eq!(rig.config(), b"<fullscreen>true</fullscreen>");
    assert_eq!(
        fs::read(rig.path("graphicPacks/pack/rules.txt")).expect("pack"),
        b"mine",
        "a folder apply placed is put back too"
    );
    assert_eq!(report.exit_code(), 1);
    assert!(!report.good());
    let notes = rig.notes.borrow();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].0, Urgency::Critical);
    let installed = Installed::read(&rig.store).expect("record");
    assert_eq!(installed.get("cemu").expect("recorded").version, "unknown");
    assert!(
        !rig.store.rollback("cemu").exists(),
        "no rollback is offered to the build that is installed"
    );
}

#[test]
fn one_emulator_failing_does_not_stop_the_flatpak_after_it() {
    let rig = Rig::new();
    rig.unreachable.borrow_mut().push("cemu".to_owned());
    let flatpak = FakeFlatpak::default();

    let report = rig.run(&["cemu", "eden"], &flatpak);

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Failed(why) if why.contains("could not be reached")),
        "{report:?}"
    );
    assert!(
        matches!(outcome(&report, "eden"), Outcome::Updated { .. }),
        "{report:?}"
    );
    assert_eq!(
        flatpak.calls_of("deploy"),
        [format!(
            "deploy --system app/dev.eden_emu.eden/x86_64/stable {COMMIT_NEW}"
        )]
    );
    let installed = Installed::read(&rig.store).expect("record");
    assert_eq!(
        installed.get("eden").expect("recorded").commit.as_deref(),
        Some(COMMIT_NEW)
    );
    assert_eq!(report.exit_code(), 1);
    let notes = rig.notes.borrow();
    assert_eq!(notes.len(), 1, "only the failure is notified: {notes:?}");
    assert_eq!(notes[0].0, Urgency::Critical);
}

#[test]
fn a_flatpak_whose_apply_fails_is_deployed_back_to_its_previous_commit() {
    let rig = Rig::new();
    rig.apply_fails.borrow_mut().push("eden".to_owned());
    let flatpak = FakeFlatpak::default();

    rig.run(&["eden"], &flatpak);

    assert_eq!(
        flatpak.calls_of("deploy"),
        [
            format!("deploy --system app/dev.eden_emu.eden/x86_64/stable {COMMIT_NEW}"),
            format!("deploy --system app/dev.eden_emu.eden/x86_64/stable {COMMIT_OLD}"),
        ]
    );
}

#[test]
fn a_refused_deploy_is_a_failure_with_the_build_unchanged() {
    let rig = Rig::new();
    let flatpak = FakeFlatpak::default().failing("deploy", "Deploy not allowed for user");

    let report = rig.run(&["eden"], &flatpak);

    assert!(
        matches!(outcome(&report, "eden"), Outcome::Failed(why) if why.contains("not allowed")),
        "{report:?}"
    );
    assert!(rig.applied.borrow().is_empty());
    assert!(!rig.store.rollback("eden").exists());
}

#[test]
fn a_running_emulator_is_skipped_and_the_others_go_on() {
    let rig = Rig::new();
    rig.running.borrow_mut().push("cemu".to_owned());

    let report = rig.run(&["cemu", "eden"], &FakeFlatpak::default());

    assert!(matches!(outcome(&report, "cemu"), Outcome::Running(_)));
    assert!(matches!(outcome(&report, "eden"), Outcome::Updated { .. }));
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert_eq!(report.exit_code(), 0);
}

#[test]
fn while_es_de_runs_the_whole_run_is_postponed_and_does_not_count() {
    let rig = Rig::new();
    *rig.frontend.borrow_mut() = Some("ES-DE is running".to_owned());

    let report = rig.run(&[], &FakeFlatpak::default());

    assert_eq!(report.postponed.as_deref(), Some("ES-DE is running"));
    assert!(report.emulators.is_empty());
    assert!(!report.good(), "a postponed run is not a good run");
    assert_eq!(report.exit_code(), 0);
    assert_eq!(rig.installed(), b"cemu 2.6");
}

#[test]
fn with_no_emulator_named_every_target_is_gone_through_and_the_others_are_listed() {
    let rig = Rig::new();

    let report = rig.run(&[], &FakeFlatpak::default());

    let names: Vec<&str> = report
        .emulators
        .iter()
        .map(|done| done.emulator.as_str())
        .collect();
    assert_eq!(names, ["cemu", "eden", "rpcs3"]);
    assert!(
        matches!(outcome(&report, "rpcs3"), Outcome::NotUpdated(why) if why.contains("generic")),
        "{report:?}"
    );
    assert!(report.text().contains("rpcs3: not updated by emukeep"));
}

#[test]
fn an_interruption_during_apply_puts_the_build_and_the_config_back_and_stops() {
    let rig = Rig::new();
    *rig.interrupt_at_apply.borrow_mut() = true;

    let report = rig.run(&["cemu", "eden"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Interrupted(why) if why.contains("put back")),
        "{report:?}"
    );
    assert!(
        matches!(outcome(&report, "eden"), Outcome::Interrupted(why) if why.contains("not started")),
        "eden is listed as not started: {report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert_eq!(rig.config(), b"<fullscreen>true</fullscreen>");
    assert_eq!(report.exit_code(), 1);
    assert!(
        !report.good(),
        "an interrupted run does not count for the schedule"
    );
}

#[test]
fn an_interrupted_probe_promotes_nothing_even_when_inconclusive_is_accepted() {
    let rig = Rig::new();
    *rig.interrupt_at_probe.borrow_mut() = true;

    let report = rig.run_with(&["cemu", "eden"], &FakeFlatpak::default(), true, false);

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Interrupted(_)),
        "{report:?}"
    );
    assert!(
        matches!(outcome(&report, "eden"), Outcome::Interrupted(_)),
        "{report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert!(rig.applied.borrow().is_empty());
    assert!(!rig.store.staging("cemu").exists());
    assert!(!report.good());
}

#[test]
fn a_record_another_tool_made_stale_is_replaced_by_the_build_on_disk() {
    let rig = Rig::new();
    let stale = "0".repeat(64);
    fs::create_dir_all(rig.store.root()).expect("store");
    fs::write(
        rig.store.installed(),
        format!(
            "[cemu]\nversion = \"v2.5\"\nsha256 = \"{stale}\"\nsource = \"GitHub release v2.5\"\ndate = \"2026-12-01T10:00:00Z\"\n"
        ),
    )
    .expect("stale record");

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Updated { .. }),
        "{report:?}"
    );
    let previous =
        Installed::read_at(&rig.store.rollback("cemu").join("previous.toml")).expect("previous");
    let previous = previous.get("cemu").expect("kept");
    assert_eq!(previous.version, "unknown", "{previous:?}");
    assert_ne!(previous.sha256.as_deref(), Some(stale.as_str()));
}

#[test]
fn a_failed_promotion_keeps_the_rollback_to_the_last_one_that_held() {
    let rig = Rig::new();
    let keep = rig.store.rollback("cemu");
    fs::create_dir_all(&keep).expect("kept");
    fs::write(keep.join("build"), b"cemu 2.5").expect("kept build");
    fs::write(keep.join("previous.toml"), b"kept record").expect("kept record");
    rig.apply_fails.borrow_mut().push("cemu".to_owned());

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Failed(_)),
        "{report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.6");
    assert_eq!(fs::read(keep.join("build")).expect("kept"), b"cemu 2.5");
    assert_eq!(
        fs::read(keep.join("previous.toml")).expect("kept"),
        b"kept record"
    );
    assert!(!rig.store.staging("cemu").exists());
}

#[test]
fn an_older_candidate_is_refused_without_allow_downgrade() {
    let rig = Rig::new();
    *rig.older.borrow_mut() = true;
    *rig.candidate_tag.borrow_mut() = "v2.5".to_owned();

    let report = rig.run(&["cemu"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::NoUpdate(why) if why.contains("--allow-downgrade")),
        "{report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.6");
}

#[test]
fn a_downgrade_with_no_backup_from_its_version_is_refused_even_when_allowed() {
    let rig = Rig::new();
    *rig.older.borrow_mut() = true;
    *rig.candidate_tag.borrow_mut() = "v2.5".to_owned();

    let report = rig.run_with(&["cemu"], &FakeFlatpak::default(), false, true);

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::NoUpdate(why) if why.contains("no config backup")),
        "{report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.6");
}

#[test]
fn an_allowed_downgrade_restores_the_backup_from_its_version_before_apply() {
    let rig = Rig::new();
    let config = rig.path("config/settings.xml");
    fs::write(&config, b"<written by 2.5/>").expect("old config");
    Backup::take(
        &rig.store,
        "20261101T100000Z",
        "cemu",
        "2.5",
        std::slice::from_ref(&config),
        &[],
    )
    .expect("an old backup");
    fs::write(&config, b"<fullscreen>true</fullscreen>").expect("config now");
    *rig.older.borrow_mut() = true;
    *rig.candidate_tag.borrow_mut() = "v2.5".to_owned();
    rig.verdict("cemu", affected("cemu"));

    let report = rig.run_with(&["cemu"], &FakeFlatpak::default(), false, true);

    assert!(
        matches!(outcome(&report, "cemu"), Outcome::Updated { .. }),
        "the probe is not asked: {report:?}"
    );
    assert_eq!(rig.installed(), b"cemu 2.7");
    assert_eq!(*rig.config_seen.borrow(), [b"<written by 2.5/>".to_vec()]);
}

/// A `flatpak` with one app installed that no step of [`Rig`] handles.
fn with_a_browser() -> FakeFlatpak {
    FakeFlatpak {
        apps: Some(vec![InstalledApp {
            installation: Installation::User,
            app_ref: "app/com.google.Chrome/x86_64/stable".to_owned(),
        }]),
        ..FakeFlatpak::default()
    }
}

#[test]
fn a_full_run_lists_the_other_flatpaks_as_not_updated_and_stays_good() {
    let rig = Rig::new();

    let report = rig.run(&[], &with_a_browser());

    assert!(
        report
            .text()
            .contains("flatpak user app/com.google.Chrome/x86_64/stable: not updated by emukeep\n"),
        "{}",
        report.text()
    );
    assert!(report.good(), "{report:?}");
}

#[test]
fn a_run_of_named_emulators_lists_no_other_flatpak() {
    let rig = Rig::new();
    let flatpak = with_a_browser();

    let report = rig.run(&["cemu"], &flatpak);

    assert!(!report.text().contains("Chrome"), "{}", report.text());
    assert_eq!(flatpak.calls_of("installed_apps"), Vec::<String>::new());
}

#[test]
fn flatpaks_that_cannot_be_listed_are_a_note_and_not_a_failure() {
    let rig = Rig::new();
    let flatpak = with_a_browser().failing("installed_apps --system", "flatpak ended with code 1");

    let report = rig.run(&[], &flatpak);

    assert!(
        report.text().contains(
            "note: the other installed Flatpaks cannot be listed: flatpak ended with code 1\n"
        ),
        "{}",
        report.text()
    );
    assert!(!report.text().contains("Chrome"), "{}", report.text());
    assert_eq!(report.exit_code(), 0);
    assert!(report.good(), "{report:?}");
}

#[test]
fn a_target_that_updates_itself_is_said_to_even_while_it_runs() {
    let rig = Rig::new();
    rig.running.borrow_mut().push("vita3k".to_owned());

    let report = rig.run(&["vita3k"], &FakeFlatpak::default());

    assert!(
        matches!(outcome(&report, "vita3k"), Outcome::NotUpdated(_)),
        "{report:?}"
    );
}
