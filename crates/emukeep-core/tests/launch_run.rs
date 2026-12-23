//! The steps of a launch, in order, and what each failure does: a fake machine records what was
//! asked of it, and a fake hook runner what was run.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use emukeep_core::launch::{
    Decision, Entries, GameEntries, HookEnd, Hooks, Level, Log, Request, Running, StartCommand,
    Steps, TargetEntries, prepare,
};

#[derive(Default)]
struct Machine {
    calls: RefCell<Vec<String>>,
    running: Running,
    start: Option<StartCommand>,
    checks: Option<String>,
    apply: Option<Result<Vec<String>, String>>,
    drift_blocked: Option<String>,
    drift: Option<Result<Vec<String>, String>>,
    entries: Option<Result<TargetEntries, String>>,
    native: Option<Result<Option<String>, String>>,
    quit_combo: bool,
}

impl Machine {
    fn good() -> Self {
        Self {
            start: Some(StartCommand::program("/apps/emu.AppImage")),
            ..Self::default()
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn record(&self, call: &str) {
        self.calls.borrow_mut().push(call.to_owned());
    }
}

impl Steps for Machine {
    fn running(&self) -> Running {
        self.record("refusal");
        self.running
    }

    fn start(&self) -> Result<StartCommand, String> {
        self.record("start");
        self.start
            .clone()
            .ok_or_else(|| "no install of emu".to_owned())
    }

    fn missing_checks(&self) -> Option<String> {
        self.record("checks");
        self.checks.clone()
    }

    fn apply(&self) -> Result<Vec<String>, String> {
        self.record("apply");
        self.apply
            .clone()
            .unwrap_or_else(|| Ok(vec!["written emu".to_owned()]))
    }

    fn drift_blocked(&self) -> Option<String> {
        self.record("automap");
        self.drift_blocked.clone()
    }

    fn drift_fix(&self) -> Result<Vec<String>, String> {
        self.record("drift");
        self.drift.clone().unwrap_or_else(|| Ok(Vec::new()))
    }

    fn entries(&self) -> Result<TargetEntries, String> {
        self.record("entries");
        self.entries
            .clone()
            .unwrap_or_else(|| Ok(TargetEntries::default()))
    }

    fn native_game(&self, _: Option<&Path>, _: &[String]) -> Result<Option<String>, String> {
        self.record("native id");
        self.native.clone().unwrap_or(Ok(None))
    }

    fn quit_combo(&self) -> bool {
        self.quit_combo
    }
}

/// One hook run: the command, the environment it was given and the time it was given.
type Ran = (Vec<String>, Vec<(String, String)>, Duration);

/// Runs what it is told and records each command with its environment.
struct FakeHooks {
    ran: RefCell<Vec<Ran>>,
    ends: RefCell<Vec<HookEnd>>,
}

impl FakeHooks {
    fn new(ends: Vec<HookEnd>) -> Self {
        Self {
            ran: RefCell::default(),
            ends: RefCell::new(ends),
        }
    }
}

impl Hooks for FakeHooks {
    fn run(&self, command: &[String], env: &[(String, String)], timeout: Duration) -> HookEnd {
        self.ran
            .borrow_mut()
            .push((command.to_vec(), env.to_vec(), timeout));
        let mut ends = self.ends.borrow_mut();
        if ends.is_empty() {
            HookEnd::Exited(Some(0))
        } else {
            ends.remove(0)
        }
    }
}

struct Launched {
    decision: Decision,
    log: String,
}

fn go(machine: &Machine, hooks: &FakeHooks, args: &[&str]) -> Launched {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    let mut log = Log::at(&path, || 1_800_000_000);
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let decision = prepare(
        &Request {
            emulator: "emu",
            args: &args,
            home: Path::new("/path/to/home"),
            began: Instant::now(),
        },
        machine,
        hooks,
        &mut log,
    );
    log.flush();
    Launched {
        decision,
        log: std::fs::read_to_string(&path).unwrap_or_default(),
    }
}

fn started(run: &Launched) -> &emukeep_core::launch::Launching {
    match &run.decision {
        Decision::Start(launching) => launching,
        Decision::Refused(why) => panic!("refused: {why}\n{}", run.log),
    }
}

#[test]
fn the_steps_run_in_order_then_the_emulator_starts() {
    let machine = Machine::good();

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    assert_eq!(
        machine.calls(),
        [
            "refusal",
            "start",
            "checks",
            "apply",
            "automap",
            "drift",
            "entries",
            "native id"
        ]
    );
    assert_eq!(
        started(&run).invocation.program,
        Path::new("/apps/emu.AppImage")
    );
}

#[test]
fn an_emulator_that_runs_is_refused_before_anything_else() {
    let machine = Machine {
        running: Running::Yes,
        ..Machine::good()
    };
    let hooks = FakeHooks::new(vec![]);

    let run = go(&machine, &hooks, &[]);

    assert!(matches!(&run.decision, Decision::Refused(why) if why.starts_with("emu runs")));
    assert_eq!(
        machine.calls(),
        ["refusal"],
        "no apply, no fix, nothing read"
    );
    assert!(hooks.ran.borrow().is_empty(), "no hook");
    assert!(run.log.contains("refused"), "{}", run.log);
}

#[test]
fn an_emulator_whose_processes_cannot_be_listed_is_logged_and_still_started() {
    let machine = Machine {
        running: Running::CannotTell,
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    assert!(
        matches!(run.decision, Decision::Start(_)),
        "{:?}",
        run.decision
    );
    assert!(
        machine.calls().contains(&"apply".to_owned()),
        "apply still runs and judges it"
    );
    assert!(run.log.contains("cannot be told"), "{}", run.log);
}

#[test]
fn an_install_that_cannot_be_started_is_refused() {
    let machine = Machine {
        start: None,
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    assert!(matches!(&run.decision, Decision::Refused(why) if why == "no install of emu"));
    assert_eq!(machine.calls(), ["refusal", "start"]);
}

#[test]
fn a_failed_apply_is_logged_and_the_emulator_still_starts() {
    let machine = Machine {
        apply: Some(Err("refused: the config cannot be read".to_owned())),
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    started(&run);
    assert!(
        run.log
            .contains("failure  apply: refused: the config cannot be read"),
        "{}",
        run.log
    );
    assert!(
        machine.calls().contains(&"drift".to_owned()),
        "the drift fix still runs"
    );
}

#[test]
fn a_failed_drift_fix_is_logged_and_the_emulator_still_starts() {
    let machine = Machine {
        drift: Some(Err("SDL3 did not load".to_owned())),
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    started(&run);
    assert!(
        run.log.contains("failure  drift fix: SDL3 did not load"),
        "{}",
        run.log
    );
}

#[test]
fn a_failed_check_of_launch_is_logged_and_each_step_is_left_to_its_own_checks() {
    let machine = Machine {
        checks: Some("install of emu: no version table".to_owned()),
        apply: Some(Err(
            "refused emu: install of emu: no version table".to_owned()
        )),
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    started(&run);
    let calls = machine.calls();
    assert!(
        calls.contains(&"apply".to_owned()) && calls.contains(&"drift".to_owned()),
        "a check apply needs does not cost the drift fix: {calls:?}"
    );
    assert!(
        run.log.contains("failure  apply: refused emu"),
        "{}",
        run.log
    );
    assert!(
        run.log.contains("install of emu: no version table"),
        "{}",
        run.log
    );
}

#[test]
fn a_target_automap_rewrites_gets_no_drift_fix_and_the_launch_goes_on() {
    let machine = Machine {
        drift_blocked: Some("AutoMap is on for emu".to_owned()),
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    started(&run);
    assert!(!machine.calls().contains(&"drift".to_owned()));
    assert!(
        run.log
            .contains("warning  no drift fix: AutoMap is on for emu"),
        "{}",
        run.log
    );
    assert!(
        machine.calls().contains(&"apply".to_owned()),
        "apply is not an AutoMap matter"
    );
}

#[test]
fn an_intent_that_does_not_load_starts_the_emulator_without_launch_entries() {
    let machine = Machine {
        entries: Some(Err("emulators/emu.toml:3: two games".to_owned())),
        ..Machine::good()
    };
    let hooks = FakeHooks::new(vec![]);

    let run = go(&machine, &hooks, &["game.iso"]);

    assert_eq!(started(&run).invocation.args, ["game.iso"]);
    assert!(hooks.ran.borrow().is_empty());
    assert!(
        run.log
            .contains("failure  launch entries: emulators/emu.toml:3: two games"),
        "{}",
        run.log
    );
}

fn entries_with(env: &str, args: &[&str], before: Option<&[&str]>) -> Entries {
    Entries {
        env: BTreeMap::from([("WHO".to_owned(), env.to_owned())]),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        flatpak_env: BTreeMap::new(),
        before: before.map(|b| b.iter().map(|a| (*a).to_owned()).collect()),
    }
}

fn configured() -> TargetEntries {
    TargetEntries {
        emulator: entries_with("emulator", &["--emulator"], Some(&["emu-hook"])),
        games: vec![
            GameEntries {
                id: "GALE01".to_owned(),
                rom: Some("/roms/gc/Melee*".to_owned()),
                entries: entries_with("game", &["--game"], Some(&["game-hook", "--arg"])),
            },
            GameEntries {
                id: "RSBE01".to_owned(),
                rom: None,
                entries: entries_with("native", &["--native"], None),
            },
        ],
    }
}

#[test]
fn the_game_found_by_its_id_adds_its_entries_to_the_emulators() {
    let machine = Machine {
        entries: Some(Ok(configured())),
        native: Some(Ok(Some("RSBE01".to_owned()))),
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &["-b"]);

    let invocation = &started(&run).invocation;
    assert_eq!(invocation.args, ["--emulator", "--native", "-b"]);
    assert_eq!(invocation.env, [("WHO".to_owned(), "native".to_owned())]);
}

#[test]
fn the_game_found_by_its_rom_glob_adds_its_entries_when_its_id_is_unreadable() {
    let dir = tempfile::tempdir().expect("temp dir");
    let rom = dir.path().join("Melee.rvz");
    std::fs::write(&rom, "disc").expect("write the ROM");
    let mut configured = configured();
    configured.games[0].rom = Some(format!("{}/Melee*", dir.path().display()));
    let machine = Machine {
        entries: Some(Ok(configured)),
        native: Some(Err("the disc cannot be read".to_owned())),
        ..Machine::good()
    };

    let run = go(
        &machine,
        &FakeHooks::new(vec![]),
        &["-b", rom.to_str().expect("UTF-8")],
    );

    assert_eq!(started(&run).invocation.args[..2], ["--emulator", "--game"]);
    assert!(
        run.log
            .contains("failure  game id: the disc cannot be read"),
        "{}",
        run.log
    );
}

#[test]
fn a_game_that_matches_nothing_gets_only_the_emulators_entries() {
    let machine = Machine {
        entries: Some(Ok(configured())),
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &["-b"]);

    assert_eq!(started(&run).invocation.args, ["--emulator", "-b"]);
}

#[test]
fn a_rom_two_games_match_is_logged_and_gets_no_game_entries() {
    let dir = tempfile::tempdir().expect("temp dir");
    let rom = dir.path().join("Melee.rvz");
    std::fs::write(&rom, "disc").expect("write the ROM");
    let mut configured = configured();
    configured.games[0].rom = Some(format!("{}/**", dir.path().display()));
    configured.games[1].rom = Some(format!("{}/Melee*", dir.path().display()));
    let machine = Machine {
        entries: Some(Ok(configured)),
        ..Machine::good()
    };

    let run = go(
        &machine,
        &FakeHooks::new(vec![]),
        &[rom.to_str().expect("UTF-8")],
    );

    assert_eq!(started(&run).invocation.args[0], "--emulator");
    assert_eq!(started(&run).invocation.args.len(), 2);
    assert!(
        run.log.contains("GALE01") && run.log.contains("RSBE01"),
        "{}",
        run.log
    );
}

#[test]
fn the_rom_is_the_last_argument_that_names_an_existing_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let first = dir.path().join("a.iso");
    let last = dir.path().join("b.iso");
    std::fs::write(&first, "a").expect("write");
    std::fs::write(&last, "b").expect("write");
    let machine = Machine {
        entries: Some(Ok(TargetEntries {
            emulator: entries_with("e", &[], Some(&["hook"])),
            games: vec![],
        })),
        ..Machine::good()
    };
    let hooks = FakeHooks::new(vec![]);

    go(
        &machine,
        &hooks,
        &[
            first.to_str().expect("UTF-8"),
            last.to_str().expect("UTF-8"),
            "--missing.iso",
        ],
    );

    let env = &hooks.ran.borrow()[0].1;
    assert!(
        env.contains(&("EMUKEEP_ROM".to_owned(), last.display().to_string())),
        "{env:?}"
    );
    assert!(env.contains(&("EMUKEEP_EMULATOR".to_owned(), "emu".to_owned())));
}

#[test]
fn the_emulators_hook_runs_before_the_games_each_with_the_thirty_second_limit() {
    let mut configured = configured();
    configured.games[0].rom = Some("/roms/gc/*".to_owned());
    let machine = Machine {
        entries: Some(Ok(configured)),
        native: Some(Ok(Some("GALE01".to_owned()))),
        ..Machine::good()
    };
    let hooks = FakeHooks::new(vec![]);

    go(&machine, &hooks, &[]);

    let ran = hooks.ran.borrow();
    let commands: Vec<&Vec<String>> = ran.iter().map(|(command, ..)| command).collect();
    assert_eq!(
        commands,
        [
            &vec!["emu-hook".to_owned()],
            &vec!["game-hook".to_owned(), "--arg".to_owned()]
        ]
    );
    assert!(
        ran.iter()
            .all(|(_, _, timeout)| *timeout == Duration::from_secs(30))
    );
}

#[test]
fn a_hook_that_fails_times_out_or_cannot_start_is_logged_and_the_launch_goes_on() {
    let mut configured = configured();
    configured.games[0].rom = Some("/roms/gc/*".to_owned());
    let machine = Machine {
        entries: Some(Ok(configured)),
        native: Some(Ok(Some("GALE01".to_owned()))),
        ..Machine::good()
    };
    let hooks = FakeHooks::new(vec![HookEnd::Exited(Some(7)), HookEnd::TimedOut]);

    let run = go(&machine, &hooks, &[]);

    started(&run);
    assert!(
        run.log
            .contains("failure  hook emu-hook exited with code 7"),
        "{}",
        run.log
    );
    assert!(
        run.log
            .contains("failure  hook game-hook timed out after 30 s"),
        "{}",
        run.log
    );

    let hooks = FakeHooks::new(vec![HookEnd::NotStarted("emu-hook: not found".to_owned())]);
    let run = go(&machine, &hooks, &[]);
    started(&run);
    assert!(
        run.log
            .contains("failure  hook emu-hook could not start: emu-hook: not found"),
        "{}",
        run.log
    );
}

#[test]
fn the_decision_says_whether_the_launch_stays_the_parent() {
    let machine = Machine {
        quit_combo: true,
        ..Machine::good()
    };

    let run = go(&machine, &FakeHooks::new(vec![]), &[]);

    assert!(started(&run).parent);
    assert!(!started(&go(&Machine::good(), &FakeHooks::new(vec![]), &[])).parent);
}

#[test]
fn the_log_says_how_long_the_work_before_the_start_took() {
    let run = go(&Machine::good(), &FakeHooks::new(vec![]), &[]);

    assert!(run.log.contains("ready to start after "), "{}", run.log);
    let _ = (PathBuf::new(), Level::Step);
}
