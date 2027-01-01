use emukeep_core::apply::{self, Adapters, Machine, Report, Request};
use emukeep_core::doctor::{AdapterSource, Feature, Gate, Targets};

use super::doctor::Fixture;

pub const RPCS3: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
                         [process]\nname = \"rpcs3\"\n";

pub fn rpcs3_with(entries: &str) -> String {
    format!("{RPCS3}{entries}")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Flags {
    pub dry_run: bool,
    pub force: bool,
}

pub fn run<S: AdapterSource + Adapters>(
    fixture: &Fixture,
    source: &S,
    names: &[&str],
    flags: Flags,
) -> Report {
    run_displayed(fixture, source, names, flags, None)
}

pub fn run_displayed<S: AdapterSource + Adapters>(
    fixture: &Fixture,
    source: &S,
    names: &[&str],
    flags: Flags,
    display: Option<&emukeep_core::display::Matched>,
) -> Report {
    let report = fixture.examine_with(source);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    let gate = |name: &str| report.admission(name);
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    apply::run(
        intent,
        &Machine {
            adapters: source,
            processes: fixture.processes.as_ref(),
            gate: &gate,
            layouts: &NoLayouts,
            first_run: &NoFirstRun,
        },
        &Request {
            targets: &names,
            dry_run: flags.dry_run,
            force: flags.force,
            display,
        },
    )
}

pub fn add_demo(fixture: &Fixture) {
    let config = fixture.home.path().join(".config/demo/config.yml");
    std::fs::create_dir_all(config.parent().expect("a parent")).expect("create the demo dir");
    std::fs::write(&config, "Video:\n  Scale: 100\n").expect("write the demo config");
    fixture.intent_file(
        "emulators/demo.toml",
        "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n\
         [process]\nname = \"demo\"\n[\"config.yml\".Video]\nScale = 200\n",
    );
}

pub fn machine(home: &str, name: &str, toml: &str) -> Fixture {
    let fixture = Fixture {
        home: super::homes::Home::from_fixture(home),
        processes: Box::new(super::contract::FakeProcesses::default()),
    };
    fixture.intent_file(&format!("emulators/{name}.toml"), toml);
    fixture
}

pub fn registry(fixture: &Fixture) -> emukeep_core::adapters::AdapterRegistry {
    use emukeep_core::adapters::{AdapterRegistry, Host};
    AdapterRegistry::on(Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    })
}

pub fn run_admitted<S: Adapters + AdapterSource>(
    fixture: &Fixture,
    source: &S,
    flags: Flags,
) -> Report {
    let report = fixture.examine_with(source);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    apply::run(
        intent,
        &Machine {
            adapters: source,
            processes: fixture.processes.as_ref(),
            gate: &|_| apply::Admission::Go { warnings: vec![] },
            layouts: &NoLayouts,
            first_run: &NoFirstRun,
        },
        &Request {
            targets: &[],
            dry_run: flags.dry_run,
            force: flags.force,
            display: None,
        },
    )
}

pub struct NoLayouts;

impl apply::Layouts for NoLayouts {
    fn plan(
        &self,
        _: &emukeep_core::intent::Intent,
        _: &str,
        _: &dyn emukeep_core::adapters::Adapter,
        _: &emukeep_core::adapters::Install,
    ) -> Result<emukeep_core::layout::LayoutPlan, String> {
        Ok(emukeep_core::layout::LayoutPlan {
            connected: Vec::new(),
            players: vec![emukeep_core::layout::PlayerPlan {
                slot: 0,
                pad: None,
                handheld: false,
                systems: std::collections::BTreeMap::new(),
            }],
            absent: Vec::new(),
            hotkeys: None,
            docked: false,
            warnings: Vec::new(),
        })
    }
}

pub struct NoFirstRun;

impl apply::FirstRun for NoFirstRun {
    fn start(&self, _: &apply::Start<'_>) -> Result<(), String> {
        Err("no first run in this test".to_owned())
    }

    fn guarded(&self, run: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        run()
    }

    fn interrupted(&self) -> bool {
        false
    }
}
