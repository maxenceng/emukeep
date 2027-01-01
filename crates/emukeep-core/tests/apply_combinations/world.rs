//! One fixture home a target's combinations are applied to, restored between them, with the intent
//! dir outside it. Nothing here asks the machine for its programs, pads or processes.

use std::fs;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::apply::{self, Admission, Machine, Request, Status};
use emukeep_core::display::{Detection, Matched, Reading};
use emukeep_core::intent::{self, DEFAULT_PROFILE, Intent};

use crate::model::{Line, Set, Target};
use crate::state::{self, Snapshot};
use crate::support::apply::NoFirstRun;
use crate::support::contract::FakeProcesses;
use crate::support::homes::Home;
use crate::support::layouts::Pads;

/// How an apply ended: its status, or why nothing was written.
#[derive(Debug, Clone)]
pub enum Ended {
    Written,
    Unchanged,
    Refused(String),
}

pub struct World<'a> {
    pub target: &'a Target,
    home: Home,
    intent: tempfile::TempDir,
    /// The home as it is before any apply.
    pub original: Snapshot,
    now: Snapshot,
    /// The intent files as last written.
    written: Vec<(String, String)>,
    pub applies: usize,
}

impl<'a> World<'a> {
    pub fn new(target: &'a Target) -> Self {
        let home = Home::from_fixture(target.home);
        (target.setup)(home.path());
        let intent = tempfile::tempdir().expect("temp dir");
        let original = state::snapshot(home.path(), &Snapshot::new());
        let world = Self {
            target,
            home,
            intent,
            now: original.clone(),
            original,
            written: Vec::new(),
            applies: 0,
        };
        for (name, text) in &target.files {
            world.put_files(name, text);
        }
        world
    }

    /// A file of the intent's `files/`, besides the table's.
    pub fn put_files(&self, name: &str, text: &str) {
        let path = self.intent.path().join("files").join(name);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create files/");
        fs::write(path, text).expect("write a file of files/");
    }

    /// Puts the home back to `wanted`.
    pub fn restore(&mut self, wanted: &Snapshot) {
        state::restore(self.home.path(), &self.now, wanted);
        self.now.clone_from(wanted);
    }

    pub fn now(&self) -> &Snapshot {
        &self.now
    }

    pub fn registry(&self) -> AdapterRegistry {
        AdapterRegistry::on(Host {
            path: vec![self.home.path().join("usr/bin")],
            flatpak_system: None,
            ..Host::at(self.home.path())
        })
    }

    fn write_intent(&mut self, set: Set, more: &[Line]) {
        let files = self.target.intent(set, more);
        if files == self.written {
            return;
        }
        for (name, _) in &self.written {
            if !files.iter().any(|(kept, _)| kept == name) {
                fs::remove_file(self.intent.path().join(name)).expect("clear the intent");
            }
        }
        for (name, text) in &files {
            let path = self.intent.path().join(name);
            fs::create_dir_all(path.parent().expect("a parent")).expect("create the intent dir");
            fs::write(path, text).expect("write an intent file");
        }
        self.written = files;
    }

    /// `apply` of the intent of `set` and `more` with `pads` pads connected, on the home as it is.
    pub fn apply(&mut self, set: Set, pads: usize, more: &[Line]) -> Ended {
        self.write_intent(set, more);
        self.applies += 1;
        let registry = self.registry();
        let intent = match intent::load(self.intent.path(), &registry) {
            Ok(intent) => intent,
            Err(problems) => {
                let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
                return Ended::Refused(lines.join("; "));
            }
        };
        let display = matched(&intent);
        let pads = Pads {
            pads: Some((0..pads).map(self.target.pad).collect()),
            docked: self.target.docked,
        };
        let report = apply::run(
            &intent,
            &Machine {
                adapters: &registry,
                processes: &FakeProcesses::default(),
                gate: &|_| Admission::Go { warnings: vec![] },
                layouts: &pads,
                first_run: &NoFirstRun,
            },
            &Request {
                targets: &[],
                dry_run: false,
                force: false,
                display: display.as_ref(),
            },
        );
        self.now = state::snapshot(self.home.path(), &self.now);
        match report.targets.first() {
            // A frontend the intent says nothing of is no target of it.
            None => Ended::Unchanged,
            Some(outcome) => match outcome.status {
                Status::Written => Ended::Written,
                Status::Unchanged => Ended::Unchanged,
                _ => Ended::Refused(outcome.reason.clone().unwrap_or_default()),
            },
        }
    }
}

/// The `default` display profile of `intent`, as matched.
pub fn matched(intent: &Intent) -> Option<Matched> {
    let profile = intent
        .profiles()
        .iter()
        .find(|profile| profile.name == DEFAULT_PROFILE)?;
    let unknown = || "not asked".to_owned();
    Some(Matched {
        profile: profile.name.clone(),
        why: String::new(),
        target: profile.target,
        aspect: profile.aspect,
        docked: profile.docked,
        at: profile.at.clone(),
        detection: Detection {
            device: Reading::Unknown(unknown()),
            output: Reading::Unknown(unknown()),
            gpu: Reading::Unknown(unknown()),
        },
    })
}
