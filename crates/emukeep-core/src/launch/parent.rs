//! Staying the emulator's parent: forwarding SIGTERM and SIGINT to it, closing it on the quit
//! combo, and exiting with its exit code.

use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};
use signal_hook::consts::{SIGINT, SIGTERM};

use super::close::{Closed, Closing, close};
use super::combo::Combo;
use super::evdev::{PadEvent, Pads};
use super::game::Invocation;
use super::log::{Level, Log};
use super::procs::tree_pids;
use super::x11::Windows;

/// How often a running emulator is looked at when no pad has anything to say.
const LOOK: Duration = Duration::from_millis(100);

/// What the parent reads of the machine.
pub struct Machine<'a> {
    pub pads: &'a mut dyn Pads,
    pub windows: &'a dyn Windows,
    /// Where `/proc` is, for the pids of the emulator's processes.
    pub proc_root: &'a Path,
}

/// Starts `invocation` in a process group of its own, stays its parent until it ends and returns
/// the exit code to exit with: the emulator's, or `128` and the signal when a signal ended it.
/// SIGTERM and SIGINT sent to this process are passed to the emulator's group, and a quit combo
/// held on a pad closes it.
pub fn supervise(
    invocation: &Invocation,
    machine: &mut Machine<'_>,
    log: &mut Log,
) -> Result<i32, String> {
    let (term, int) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    for (signal, flag) in [(SIGTERM, &term), (SIGINT, &int)] {
        if let Err(err) = signal_hook::flag::register(signal, Arc::clone(flag)) {
            log.note(
                Level::Failure,
                &format!("signal {signal} cannot be passed on to the emulator: {err}"),
            );
        }
    }
    let mut child = Command::new(&invocation.program)
        .args(&invocation.args)
        .envs(invocation.env.iter().map(|(name, value)| (name, value)))
        .process_group(0)
        .spawn()
        .map_err(|err| format!("{}: {err}", invocation.program.display()))?;
    let group = i32::try_from(child.id())
        .ok()
        .and_then(Pid::from_raw)
        .ok_or("the emulator's pid is not a pid")?;
    let mut combo = Combo::default();
    let mut closing = false;
    loop {
        if let Some(status) = child.try_wait().map_err(|err| err.to_string())? {
            let code = status
                .code()
                .or_else(|| status.signal().map(|signal| 128 + signal))
                .unwrap_or(1);
            log.note(
                Level::Step,
                &format!("the emulator exited with code {code}"),
            );
            return Ok(code);
        }
        for (flag, signal, name) in [
            (&term, Signal::TERM, "SIGTERM"),
            (&int, Signal::INT, "SIGINT"),
        ] {
            if flag.swap(false, Ordering::Relaxed) {
                log.note(Level::Step, &format!("{name} passed on to the emulator"));
                // Already gone is as good as passed on.
                let _ = kill_process_group(group, signal);
            }
        }
        let wait = combo.deadline().map_or(LOOK, |at| {
            at.saturating_duration_since(Instant::now()).min(LOOK)
        });
        for event in machine.pads.next(wait) {
            match event {
                PadEvent::Button {
                    pad,
                    button,
                    down: true,
                    at,
                } => combo.press(&pad, button, at),
                PadEvent::Button {
                    pad, button, at, ..
                } => combo.release(&pad, button, at),
                PadEvent::Gone(pad) => combo.forget(&pad),
            }
        }
        if !closing && combo.due(Instant::now()) {
            closing = true;
            log.note(Level::Step, "the quit combo was held: closing the emulator");
            let mut ladder = ChildClosing {
                child: &mut child,
                group,
                windows: machine.windows,
                proc_root: machine.proc_root,
            };
            let closed = close(&mut ladder);
            log.note(
                Level::Step,
                match closed {
                    Closed::Window => "the emulator closed",
                    Closed::Terminated => "the emulator needed SIGTERM",
                    Closed::Killed => "the emulator had to be killed",
                },
            );
        }
    }
}

/// The emulator being closed: a window of its tree of processes, and its process group.
struct ChildClosing<'a> {
    child: &'a mut Child,
    group: Pid,
    windows: &'a dyn Windows,
    proc_root: &'a Path,
}

impl Closing for ChildClosing<'_> {
    fn close_window(&mut self) -> bool {
        let pids = tree_pids(self.proc_root, self.child.id());
        self.windows.close(&pids)
    }

    fn terminate(&mut self) {
        let _ = kill_process_group(self.group, Signal::TERM);
    }

    fn kill(&mut self) {
        let _ = kill_process_group(self.group, Signal::KILL);
    }

    fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn wait(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Replaces this process with the emulator, so its pid is the emulator's. Returns only when it
/// could not: why.
pub fn hand_over(invocation: &Invocation) -> String {
    let err = Command::new(&invocation.program)
        .args(&invocation.args)
        .envs(invocation.env.iter().map(|(name, value)| (name, value)))
        .exec();
    format!("{}: {err}", invocation.program.display())
}
