use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;

use emukeep_core::adapters::{AdapterRegistry, Host, StartCommand};
use emukeep_core::apply::{self, FirstRun, Machine, Report, Request, Start};
use emukeep_core::doctor::{Feature, Gate, Targets};

use super::apply::{Flags, NoLayouts};
use super::doctor::Fixture;
use super::homes::Home;

pub enum Emulator {
    Writes,
    WritesNothing,
    WritesOnlyTheFirst,
    NeverEnds,
    Interrupted,
}

#[derive(Debug, Clone)]
pub struct Started {
    pub command: StartCommand,
    pub written: Vec<PathBuf>,
    pub seen: Vec<Option<String>>,
    pub guarded: bool,
}

pub struct Fake {
    pub emulator: Emulator,
    pub also: Vec<PathBuf>,
    pub started: RefCell<Vec<Started>>,
    interrupted: Cell<bool>,
    pub watched_around: Option<PathBuf>,
    pub around: RefCell<Vec<bool>>,
    guarded: Cell<bool>,
}

impl Fake {
    pub fn new(emulator: Emulator) -> Self {
        Self {
            emulator,
            also: Vec::new(),
            started: RefCell::new(Vec::new()),
            interrupted: Cell::new(false),
            watched_around: None,
            around: RefCell::new(Vec::new()),
            guarded: Cell::new(false),
        }
    }

    pub fn starts(&self) -> usize {
        self.started.borrow().len()
    }
}

fn written(path: &std::path::Path, held: Option<&str>) -> String {
    match path.extension().and_then(|e| e.to_str()) {
        Some("xml") => held
            .unwrap_or("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n</content>\n")
            .replace("</content>", "    <own>1</own>\n</content>"),
        Some("json") => "{\n  \"own\": 1\n}\n".to_owned(),
        Some("cfg") => format!("{}own = \"1\"\n", held.unwrap_or_default()),
        _ => format!("{}[Own]\nown = 1\n", held.unwrap_or_default()),
    }
}

impl Fake {
    fn look(&self) {
        if let Some(path) = &self.watched_around {
            self.around.borrow_mut().push(path.exists());
        }
    }
}

impl FirstRun for Fake {
    fn guarded(&self, run: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        self.look();
        self.guarded.set(true);
        let result = run();
        self.guarded.set(false);
        self.look();
        result
    }

    fn start(&self, start: &Start<'_>) -> Result<(), String> {
        self.started.borrow_mut().push(Started {
            command: start.command.clone(),
            written: start.written.to_vec(),
            seen: start
                .written
                .iter()
                .map(|path| fs::read_to_string(path).ok())
                .collect(),
            guarded: self.guarded.get(),
        });
        if matches!(self.emulator, Emulator::WritesNothing) {
            return Err("the emulator exited before its config was written".to_owned());
        }
        if matches!(self.emulator, Emulator::WritesOnlyTheFirst) {
            fs::write(&start.written[0], written(&start.written[0], None)).expect("it writes");
            return Err("the emulator was closed without writing its config".to_owned());
        }
        for path in start.written.iter().chain(&self.also) {
            let held = fs::read_to_string(path).ok();
            fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
            fs::write(path, written(path, held.as_deref())).expect("the emulator writes");
        }
        match self.emulator {
            Emulator::NeverEnds => {
                Err("the first run timed out after 60 s and the emulator was killed".to_owned())
            }
            Emulator::Interrupted => {
                self.interrupted.set(true);
                Err("the first run was interrupted and the emulator was killed".to_owned())
            }
            _ => Ok(()),
        }
    }

    fn interrupted(&self) -> bool {
        self.interrupted.get()
    }
}

pub fn never_run(home: &str, name: &str, toml: &str) -> Fixture {
    let fixture = Fixture {
        home: Home::from_fixture(home),
        processes: Box::new(super::contract::FakeProcesses::default()),
    };
    fixture.intent_file(&format!("emulators/{name}.toml"), toml);
    fixture
}

pub fn registry(fixture: &Fixture) -> AdapterRegistry {
    AdapterRegistry::on(Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    })
}

pub fn apply(fixture: &Fixture, fake: &Fake, flags: Flags, names: &[&str]) -> Report {
    let registry = registry(fixture);
    let report = fixture.examine_with(&registry);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    apply::run(
        intent,
        &Machine {
            adapters: &registry,
            processes: fixture.processes.as_ref(),
            gate: &|_| apply::Admission::Go { warnings: vec![] },
            layouts: &NoLayouts,
            first_run: fake,
        },
        &Request {
            targets: &names,
            dry_run: flags.dry_run,
            force: flags.force,
            display: None,
        },
    )
}
