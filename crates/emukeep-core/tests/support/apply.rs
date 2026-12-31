//! Running `apply` on a fixture machine: the doctor report gives each target's gate, as the
//! binary does, and nothing here reads a real user config.

use emukeep_core::apply::{self, Adapters, Machine, Report, Request};
use emukeep_core::doctor::{AdapterSource, Feature, Gate, Targets};

use super::doctor::Fixture;

/// The `rpcs3` generic target, which declares its file and the process that tells it runs.
pub const RPCS3: &str = "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n\
                         [process]\nname = \"rpcs3\"\n";

/// `RPCS3` with one entry that sets `Core › PPU Threads`, which the fixture config holds as 2.
pub fn rpcs3_with(entries: &str) -> String {
    format!("{RPCS3}{entries}")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Flags {
    pub dry_run: bool,
    pub force: bool,
}

/// `apply` of the named targets (all when none) on the fixture machine, with `source`'s adapters.
pub fn run<S: AdapterSource + Adapters>(
    fixture: &Fixture,
    source: &S,
    names: &[&str],
    flags: Flags,
) -> Report {
    run_displayed(fixture, source, names, flags, None)
}

/// [`run`] on a machine whose display matched `display`.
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

/// A second generic target, `demo`, whose config holds `Video: Scale: 100`, and the entry that
/// sets it to 200. Its process is one no fixture runs.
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

/// A fixture machine whose home is the fixture home `home`, with `toml` as the intent of the
/// target `name`.
pub fn machine(home: &str, name: &str, toml: &str) -> Fixture {
    let fixture = Fixture {
        home: super::homes::Home::from_fixture(home),
        processes: Box::new(super::contract::FakeProcesses::default()),
    };
    fixture.intent_file(&format!("emulators/{name}.toml"), toml);
    fixture
}

/// The registry of a machine whose binaries are in `usr/bin` of its home, as the fixture homes
/// of the named emulators have them.
pub fn registry(fixture: &Fixture) -> emukeep_core::adapters::AdapterRegistry {
    use emukeep_core::adapters::{AdapterRegistry, Host};
    AdapterRegistry::on(Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    })
}

/// `apply` with every target admitted, as when `doctor` had nothing to say: what the adapters
/// and the version tables refuse then is `apply`'s own to refuse.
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

/// No layout is planned: a machine whose pads are not asked about, in a test of something else.
/// Every target is given one player with no pad and no system, so no layout is written.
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

/// No target is started: a test of something else, whose targets have their configs.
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
