//! The checks before a target is written: whether it runs, whether it is installed, and what
//! `doctor` says of it.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::{Report, Status};
use support::apply::{Flags, rpcs3_with, run};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, Unlistable, WithEden};

const CONFIG: &str = ".config/rpcs3/config.yml";
const ENTRY: &str = "[\"config.yml\".Core]\n\"PPU Threads\" = 4\n";

fn apply(fixture: &Fixture, names: &[&str], flags: Flags) -> Report {
    run(
        fixture,
        &AdapterRegistry::new(fixture.home.path()),
        names,
        flags,
    )
}

#[test]
fn a_running_target_is_refused_and_nothing_of_it_is_written() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", &rpcs3_with(ENTRY));
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    });
    let before = fixture.home.read(CONFIG);

    // `--force` is for a list that cannot be read, not for a target known to run.
    for force in [false, true] {
        let report = apply(
            &fixture,
            &[],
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
                "rpcs3 is running: close it first, as it would overwrite what apply writes when it exits"
            )
        );
        assert!(!report.succeeded());
        assert_eq!(fixture.home.read(CONFIG), before);
    }
}

/// `ppsspp`, a generic target, with no `[process]`: nothing says it runs.
const UNDECLARED: &str =
    "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/ppsspp.ini\", format = \"ini\" }\n";
const PPSSPP_SETTING: &str = "[\"ppsspp.ini\".General]\nRunCount = 6\n";

#[test]
fn a_target_with_no_declared_process_warns_and_is_written() {
    let fixture = Fixture::new();
    let settings = ".config/ppsspp/ppsspp.ini";
    std::fs::create_dir_all(fixture.home.path().join(".config/ppsspp")).expect("dirs");
    std::fs::write(
        fixture.home.path().join(settings),
        "[General]\nRunCount = 5\n",
    )
    .expect("write");
    fixture.intent_file(
        "emulators/ppsspp.toml",
        &format!("{UNDECLARED}{PPSSPP_SETTING}"),
    );

    let report = apply(&fixture, &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(
        outcome.warnings,
        [
            "ppsspp not running: no process is declared for ppsspp, so whether it runs is not known (fix: declare its [process] name or flatpak app id in emulators/ppsspp.toml)"
        ]
    );
    assert!(fixture.home.read(settings).contains("RunCount = 6"));
}

#[test]
fn a_process_list_that_cannot_be_read_refuses_the_target_unless_forced() {
    let mut fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", &rpcs3_with(ENTRY));
    fixture.processes = Box::new(Unlistable);
    let before = fixture.home.read(CONFIG);

    let refused = apply(&fixture, &[], Flags::default());

    assert_eq!(refused.targets[0].status, Status::Refused, "{refused:?}");
    assert_eq!(
        refused.targets[0].reason.as_deref(),
        Some(
            "whether rpcs3 runs is not known, as the running processes could not be listed: close it, then run again with --force"
        )
    );
    assert_eq!(fixture.home.read(CONFIG), before);

    let forced = apply(
        &fixture,
        &[],
        Flags {
            force: true,
            ..Flags::default()
        },
    );

    assert_eq!(forced.targets[0].status, Status::Written, "{forced:?}");
    assert_eq!(
        forced.targets[0].warnings,
        [
            "rpcs3 not running: the running processes could not be listed, so whether it runs is not known (fix: make sure rpcs3 is closed before apply)"
        ]
    );
    assert!(fixture.home.read(CONFIG).contains("PPU Threads: 4"));
}

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n";

#[test]
fn a_target_with_no_install_is_skipped_and_the_run_still_succeeds() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);
    fixture.intent_file("emulators/rpcs3.toml", &rpcs3_with(ENTRY));

    let report = run(
        &fixture,
        &WithEden::new(fixture.home.path(), vec![]),
        &[],
        Flags::default(),
    );

    let statuses: Vec<_> = report
        .targets
        .iter()
        .map(|t| (&*t.target, t.status))
        .collect();
    assert_eq!(
        statuses,
        [("eden", Status::Skipped), ("rpcs3", Status::Written)],
        "one absent install does not stop the others"
    );
    assert_eq!(
        report.targets[0].reason.as_deref(),
        Some("no install of `eden` was found")
    );
    assert!(report.succeeded());
}

#[test]
fn a_target_named_on_the_command_line_with_no_install_is_refused() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/eden.toml", EDEN);

    let report = run(
        &fixture,
        &WithEden::new(fixture.home.path(), vec![]),
        &["eden"],
        Flags::default(),
    );

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(
        report.targets[0].reason.as_deref(),
        Some("no install of `eden` was found")
    );
    assert!(!report.succeeded());
}

#[test]
fn a_check_of_the_target_that_is_missing_refuses_it_with_the_check_doctor_prints() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &rpcs3_with(ENTRY).replace("~/.config/rpcs3/", "~/.config/rpcs3-moved/"),
    );

    let report = apply(&fixture, &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let moved = fixture.home.path().join(".config/rpcs3-moved/config.yml");
    assert_eq!(
        report.targets[0].reason,
        Some(format!(
            "files of rpcs3: config.yml is not at {}; a first run is not supported for this target (fix: start rpcs3 once so it writes its config, or correct the path in emulators/rpcs3.toml)",
            moved.display()
        ))
    );
}

#[test]
fn a_file_that_exists_but_cannot_be_read_is_unreadable_and_not_not_found() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", &rpcs3_with(ENTRY));
    // Not UTF-8: the file is there, and reading it as text fails.
    std::fs::write(fixture.home.path().join(CONFIG), [0xff, 0xfe, 0x00]).expect("write");

    let report = apply(&fixture, &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("could not be read"), "{reason}");
    assert!(reason.contains("config.yml"), "{reason}");
    assert!(!reason.contains("not found"), "{reason}");
}

/// The registry's catalog, with no adapter for any target.
struct NoAdapters(AdapterRegistry);

impl emukeep_core::intent::TargetCatalog for NoAdapters {
    fn kind(&self, target: &str) -> Option<emukeep_core::intent::AdapterKind> {
        self.0.kind(target)
    }

    fn semantic_keys(
        &self,
        target: &str,
        entry: emukeep_core::intent::SemanticEntry<'_>,
    ) -> Vec<emukeep_core::intent::NativeKey> {
        self.0.semantic_keys(target, entry)
    }

    fn declares_paths(&self, target: &str) -> bool {
        self.0.declares_paths(target)
    }
}

impl emukeep_core::doctor::AdapterSource for NoAdapters {
    fn adapter(
        &self,
        _: &str,
        _: &emukeep_core::intent::Target,
    ) -> Option<Box<dyn emukeep_core::adapters::Adapter>> {
        None
    }
}

impl emukeep_core::apply::Adapters for NoAdapters {
    fn adapter(
        &self,
        _: &str,
        _: &emukeep_core::intent::Target,
    ) -> Option<Box<dyn emukeep_core::adapters::Adapter>> {
        None
    }
}

#[test]
fn a_target_no_adapter_knows_is_refused() {
    let fixture = Fixture::new();
    fixture.intent_file("emulators/rpcs3.toml", &rpcs3_with(ENTRY));

    let report = run(
        &fixture,
        &NoAdapters(AdapterRegistry::new(fixture.home.path())),
        &[],
        Flags::default(),
    );

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(
        report.targets[0].reason.as_deref(),
        Some("emukeep has no adapter for `rpcs3` yet")
    );
}
