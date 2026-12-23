//! Staying the emulator's parent: its exit code, the signals passed on, the quit combo. The
//! emulators are small shell scripts, the pads and the windows fakes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use emukeep_core::launch::{
    Button, Invocation, Log, PadEvent, Pads, ParentMachine, Windows, supervise,
};

/// Pads that hold what they are told: each poll hands over the next batch.
struct FakePads(Vec<Vec<PadEvent>>);

impl Pads for FakePads {
    fn next(&mut self, wait: Duration) -> Vec<PadEvent> {
        if self.0.is_empty() {
            std::thread::sleep(wait.min(Duration::from_millis(20)));
            return Vec::new();
        }
        self.0.remove(0)
    }
}

fn press(pad: &str, button: Button, down: bool) -> PadEvent {
    PadEvent::Button {
        pad: pad.to_owned(),
        button,
        down,
        at: Instant::now(),
    }
}

/// Windows that record what they were asked for, and whether they have one to close.
struct FakeWindows {
    has: bool,
    asked: Mutex<Vec<Vec<u32>>>,
    /// A file whose appearance ends the emulator, for a window that closes it.
    closes: Option<PathBuf>,
}

impl Windows for FakeWindows {
    fn close(&self, pids: &std::collections::BTreeSet<u32>) -> bool {
        self.asked
            .lock()
            .expect("lock")
            .push(pids.iter().copied().collect());
        if self.has
            && let Some(flag) = &self.closes
        {
            fs::write(flag, "").expect("close the window");
        }
        self.has
    }
}

fn windows(has: bool, closes: Option<PathBuf>) -> FakeWindows {
    FakeWindows {
        has,
        asked: Mutex::new(Vec::new()),
        closes,
    }
}

fn emulator(script: &str) -> Invocation {
    Invocation {
        program: "sh".into(),
        args: vec!["-c".to_owned(), script.to_owned()],
        env: vec![("EMULATOR_VARIABLE".to_owned(), "set".to_owned())],
    }
}

struct Ran {
    code: Result<i32, String>,
    log: String,
    elapsed: Duration,
}

fn run(invocation: &Invocation, pads: &mut dyn Pads, windows: &dyn Windows) -> Ran {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    let mut log = Log::at(&path, || 1_800_000_000);
    let started = Instant::now();
    let code = supervise(
        invocation,
        &mut ParentMachine {
            pads,
            windows,
            proc_root: Path::new("/proc"),
        },
        &mut log,
    );
    log.flush();
    Ran {
        code,
        log: fs::read_to_string(path).unwrap_or_default(),
        elapsed: started.elapsed(),
    }
}

#[test]
fn the_launch_exits_with_the_emulators_exit_code() {
    let ran = run(
        &emulator("exit 5"),
        &mut FakePads(vec![]),
        &windows(false, None),
    );

    assert_eq!(ran.code, Ok(5));
    assert!(
        ran.log.contains("the emulator exited with code 5"),
        "{}",
        ran.log
    );
}

#[test]
fn an_emulator_ended_by_a_signal_gives_128_and_the_signal() {
    let ran = run(
        &emulator("kill -9 $$"),
        &mut FakePads(vec![]),
        &windows(false, None),
    );

    assert_eq!(ran.code, Ok(137));
}

#[test]
fn the_emulator_is_started_with_the_environment_it_was_given() {
    let dir = tempfile::tempdir().expect("temp dir");
    let out = dir.path().join("seen");
    let script = format!("printf %s \"$EMULATOR_VARIABLE\" > {}", out.display());

    run(
        &emulator(&script),
        &mut FakePads(vec![]),
        &windows(false, None),
    );

    assert_eq!(fs::read_to_string(out).expect("the emulator wrote"), "set");
}

#[test]
fn an_emulator_that_cannot_start_is_an_error_naming_it() {
    let invocation = Invocation {
        program: "/path/to/missing-emulator".into(),
        args: vec![],
        env: vec![],
    };

    let ran = run(&invocation, &mut FakePads(vec![]), &windows(false, None));

    let Err(why) = ran.code else {
        panic!("{:?}", ran.code);
    };
    assert!(why.contains("/path/to/missing-emulator"), "{why}");
}

#[test]
fn the_quit_combo_held_closes_the_emulators_window_and_the_launch_exits_with_its_code() {
    let dir = tempfile::tempdir().expect("temp dir");
    let flag = dir.path().join("closed");
    let script = format!(
        "while [ ! -e {} ]; do sleep 0.02; done; exit 3",
        flag.display()
    );
    let mut pads = FakePads(vec![vec![
        press("event5", Button::Share, true),
        press("event5", Button::Options, true),
    ]]);
    let closing = windows(true, Some(flag));

    let ran = run(&emulator(&script), &mut pads, &closing);

    assert_eq!(ran.code, Ok(3));
    assert!(
        ran.elapsed >= Duration::from_millis(600),
        "{:?}",
        ran.elapsed
    );
    assert!(ran.elapsed < Duration::from_secs(4), "{:?}", ran.elapsed);
    let asked = closing.asked.lock().expect("lock");
    assert_eq!(asked.len(), 1);
    assert!(
        !asked[0].is_empty(),
        "the pids of the emulator's tree were given"
    );
    assert!(ran.log.contains("the quit combo was held"), "{}", ran.log);
}

#[test]
fn an_emulator_with_no_window_is_sent_sigterm_through_its_group() {
    let script = "trap 'exit 7' TERM; while :; do sleep 0.02; done";
    let mut pads = FakePads(vec![vec![
        press("event5", Button::Share, true),
        press("event5", Button::Options, true),
    ]]);

    let ran = run(&emulator(script), &mut pads, &windows(false, None));

    assert_eq!(ran.code, Ok(7));
    assert!(ran.log.contains("needed SIGTERM"), "{}", ran.log);
    assert!(ran.elapsed < Duration::from_secs(3), "{:?}", ran.elapsed);
}

#[test]
fn a_press_shorter_than_the_hold_or_of_one_button_closes_nothing() {
    let script = "sleep 1.2; exit 0";
    let mut pads = FakePads(vec![
        vec![
            press("event5", Button::Share, true),
            press("event5", Button::Options, true),
        ],
        vec![press("event5", Button::Options, false)],
        vec![press("event5", Button::Options, true)],
        vec![press("event5", Button::Options, false)],
    ]);
    let closing = windows(true, None);

    let ran = run(&emulator(script), &mut pads, &closing);

    assert_eq!(ran.code, Ok(0));
    assert!(closing.asked.lock().expect("lock").is_empty());
    assert!(!ran.log.contains("quit combo"), "{}", ran.log);
}
