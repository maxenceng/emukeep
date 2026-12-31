//! `emukeep rollback`: the build kept before the last promotion goes back with the config backup
//! taken then, a Flatpak is deployed back to its previous commit, and with nothing kept nothing
//! changes.

mod support;

use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::Installation;
use emukeep_core::notify::{Notify, Urgency};
use emukeep_core::update::{
    self, Age, Builds, Candidate, Followed, HandledFlatpaks, Installed, Obtained, Promotable,
    Report, Store, UpdateRequest, UpdateSteps,
};
use support::flatpak::FakeFlatpak;

const NOW: u64 = 1_798_106_400;
const COMMIT_OLD: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const COMMIT_NEW: &str = "2222222222222222222222222222222222222222222222222222222222222222";

struct Rig {
    home: tempfile::TempDir,
    store: Store,
    running: bool,
    /// The commit the Flatpak install is deployed from now.
    deployed: std::cell::RefCell<String>,
}

impl Rig {
    fn new() -> Self {
        let home = tempfile::tempdir().expect("home");
        fs::create_dir_all(home.path().join("Applications")).expect("apps");
        fs::write(home.path().join("Applications/Cemu.AppImage"), b"cemu 2.6").expect("build");
        fs::create_dir_all(home.path().join("cache")).expect("cache");
        fs::write(home.path().join("cache/candidate.AppImage"), b"cemu 2.7").expect("candidate");
        fs::create_dir_all(home.path().join("config")).expect("config");
        fs::write(home.path().join("config/settings.xml"), b"before").expect("config");
        let store = Store::at(&home.path().join("state"));
        Self {
            home,
            store,
            running: false,
            deployed: std::cell::RefCell::new(COMMIT_OLD.to_owned()),
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.home.path().join(relative)
    }

    /// An update of both emulators, as a run would make it.
    fn update(&self, flatpak: &FakeFlatpak) {
        let report = update::update_all(
            &UpdateRequest {
                emulators: &["cemu".to_owned(), "eden".to_owned()],
                accept_inconclusive: false,
                allow_downgrade: false,
                now: NOW,
            },
            &update::UpdateMachine {
                steps: self,
                store: &self.store,
                flatpak,
                notify: self,
                interrupted: &|| false,
            },
        );
        assert!(report.good(), "{report:?}");
        *self.deployed.borrow_mut() = COMMIT_NEW.to_owned();
    }

    fn rollback(&self, emulator: &str, flatpak: &FakeFlatpak) -> Result<String, String> {
        update::rollback(
            emulator,
            &update::UpdateMachine {
                steps: self,
                store: &self.store,
                flatpak,
                notify: self,
                interrupted: &|| false,
            },
        )
    }
}

impl UpdateSteps for Rig {
    fn every_target(&self) -> Vec<String> {
        vec!["cemu".to_owned(), "eden".to_owned()]
    }

    fn frontend_running(&self) -> Option<String> {
        None
    }

    fn running(&self, emulator: &str) -> Option<String> {
        self.running.then(|| format!("{emulator} is running"))
    }

    fn handled_flatpaks(&self) -> HandledFlatpaks {
        HandledFlatpaks::default()
    }

    fn followed(&self, emulator: &str) -> Result<Followed, String> {
        let files = vec![self.path("config/settings.xml")];
        Ok(match emulator {
            "cemu" => Followed {
                promotable: Promotable::Program {
                    path: self.path("Applications/Cemu.AppImage"),
                },
                version: Some("2.6".to_owned()),
                files,
                folders: Vec::new(),
            },
            _ => Followed {
                promotable: Promotable::Flatpak {
                    installation: Installation::User,
                    app_ref: "app/dev.eden_emu.eden/x86_64/stable".to_owned(),
                    installed_commit: self.deployed.borrow().clone(),
                },
                version: Some("0.1.0".to_owned()),
                files,
                folders: Vec::new(),
            },
        })
    }

    fn admitted(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn obtain(&self, emulator: &str) -> Result<Obtained, Box<Report>> {
        Ok(Obtained::kept(match emulator {
            "cemu" => Candidate {
                tag: Some("v2.7".to_owned()),
                ..Candidate::local(&self.path("cache/candidate.AppImage"))
            },
            _ => Candidate {
                commit: Some(COMMIT_NEW.to_owned()),
                installation: Some(Installation::User),
                ..Candidate::local(&self.path("cache/checkout"))
            },
        }))
    }

    fn candidate_version(&self, _: &str, _: &Candidate) -> Age {
        Age::Newer(None)
    }

    fn probe(&self, emulator: &str, _: &Candidate) -> Report {
        Report::judged(emulator, Builds::default(), Vec::new())
    }

    fn apply(&self, _: &str) -> Result<Vec<String>, String> {
        fs::write(self.path("config/settings.xml"), b"applied for 2.7").expect("apply");
        Ok(Vec::new())
    }
}

impl Notify for Rig {
    fn notify(&self, _: Urgency, _: &str, _: &str) {}
}

#[test]
fn a_rollback_puts_back_the_kept_build_and_its_config_backup_and_records_it() {
    let rig = Rig::new();
    rig.update(&FakeFlatpak::default());
    assert_eq!(
        fs::read(rig.path("Applications/Cemu.AppImage")).expect("build"),
        b"cemu 2.7"
    );

    let done = rig
        .rollback("cemu", &FakeFlatpak::default())
        .expect("rolled back");

    assert_eq!(
        fs::read(rig.path("Applications/Cemu.AppImage")).expect("build"),
        b"cemu 2.6"
    );
    assert_eq!(
        fs::read(rig.path("config/settings.xml")).expect("config"),
        b"before"
    );
    assert!(done.contains("cemu"), "{done}");
    let installed = Installed::read(&rig.store).expect("record");
    assert_eq!(installed.get("cemu").expect("recorded").version, "unknown");
}

#[test]
fn a_flatpak_rollback_deploys_the_previous_commit() {
    let rig = Rig::new();
    rig.update(&FakeFlatpak::default());
    let flatpak = FakeFlatpak::default();

    rig.rollback("eden", &flatpak).expect("rolled back");

    assert_eq!(
        flatpak.calls_of("deploy"),
        [format!(
            "deploy --user app/dev.eden_emu.eden/x86_64/stable {COMMIT_OLD}"
        )]
    );
    let installed = Installed::read(&rig.store).expect("record");
    assert_eq!(
        installed.get("eden").expect("recorded").commit.as_deref(),
        Some(COMMIT_OLD)
    );
}

#[test]
fn with_no_previous_build_recorded_rollback_refuses_and_changes_nothing() {
    let rig = Rig::new();
    let flatpak = FakeFlatpak::default();

    let why = rig.rollback("cemu", &flatpak).expect_err("nothing kept");

    assert!(why.contains("no previous build"), "{why}");
    assert_eq!(
        fs::read(rig.path("Applications/Cemu.AppImage")).expect("build"),
        b"cemu 2.6"
    );
    assert!(flatpak.calls.borrow().is_empty());
    assert!(!rig.store.root().join("installed.toml").exists());
}

#[test]
fn a_running_emulator_is_not_rolled_back() {
    let mut rig = Rig::new();
    rig.update(&FakeFlatpak::default());
    rig.running = true;

    let why = rig
        .rollback("cemu", &FakeFlatpak::default())
        .expect_err("running");

    assert!(why.contains("running"), "{why}");
    assert_eq!(
        fs::read(rig.path("Applications/Cemu.AppImage")).expect("build"),
        b"cemu 2.7"
    );
}
