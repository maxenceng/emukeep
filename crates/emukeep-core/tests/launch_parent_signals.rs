//! SIGTERM and SIGINT sent to the launch while it is the emulator's parent are passed on to the
//! emulator. In a test binary of its own: a signal is sent to the whole process, so it must not
//! share one with another launch that is waiting.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use emukeep_core::launch::{Invocation, Log, PadEvent, Pads, ParentMachine, Windows, supervise};
use rustix::process::{Signal, getpid, kill_process};

struct NoPads;

impl Pads for NoPads {
    fn next(&mut self, wait: Duration) -> Vec<PadEvent> {
        std::thread::sleep(wait.min(Duration::from_millis(20)));
        Vec::new()
    }
}

struct NoWindows;

impl Windows for NoWindows {
    fn close(&self, _: &BTreeSet<u32>) -> bool {
        false
    }
}

fn run(script: &str) -> (Result<i32, String>, String) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("launch.log");
    let mut log = Log::at(&path, || 1_800_000_000);
    let invocation = Invocation {
        program: "sh".into(),
        args: vec!["-c".to_owned(), script.to_owned()],
        env: vec![],
    };
    let code = supervise(
        &invocation,
        &mut ParentMachine {
            pads: &mut NoPads,
            windows: &NoWindows,
            proc_root: Path::new("/proc"),
        },
        &mut log,
    );
    log.flush();
    (code, fs::read_to_string(path).unwrap_or_default())
}

#[test]
fn sigterm_and_sigint_sent_to_the_launch_are_passed_to_the_emulator() {
    for (signal, name) in [(Signal::TERM, "SIGTERM"), (Signal::INT, "SIGINT")] {
        let script = "trap 'exit 9' TERM INT; while :; do sleep 0.02; done";
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            kill_process(getpid(), signal).expect("signal this process");
        });

        let (code, log) = run(script);

        sender.join().expect("the sender ends");
        assert_eq!(code, Ok(9), "{name}");
        assert!(log.contains(&format!("{name} passed on")), "{log}");
    }
}
