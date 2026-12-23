//! Closing an emulator that has no controller quit hotkey: its window first, as its close
//! button would, then its process group, then for good.

use std::time::Duration;

/// How long each step is given before the next one is taken.
pub const GRACE: Duration = Duration::from_secs(4);

/// How often a step looks whether the emulator has gone.
const POLL: Duration = Duration::from_millis(100);

/// The emulator being closed, as the ladder reaches it. A seam, so no test signals a process.
pub trait Closing {
    /// Sends `WM_DELETE_WINDOW` to the emulator's X11 window; whether it had one to send to.
    fn close_window(&mut self) -> bool;
    /// SIGTERM to the emulator's process group.
    fn terminate(&mut self);
    /// SIGKILL to the emulator's process group.
    fn kill(&mut self);
    /// Whether the emulator still runs.
    fn running(&mut self) -> bool;
    /// Lets `time` pass.
    fn wait(&mut self, time: Duration);
}

/// What ended the emulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// It closed its window, or was gone before anything else was sent.
    Window,
    /// SIGTERM ended it.
    Terminated,
    /// It had to be killed, which skips what it saves on the way out.
    Killed,
}

/// Closes the emulator: `WM_DELETE_WINDOW`; if it has no window, or still runs [`GRACE`] later,
/// SIGTERM to its process group; if it still runs [`GRACE`] after that, SIGKILL.
pub fn close(process: &mut dyn Closing) -> Closed {
    if process.close_window() && gone_within(process, GRACE) {
        return Closed::Window;
    }
    // A window that did not exist is not a reason to wait: the first step was not taken.
    if !process.running() {
        return Closed::Window;
    }
    process.terminate();
    if gone_within(process, GRACE) {
        return Closed::Terminated;
    }
    process.kill();
    Closed::Killed
}

/// Whether the emulator is gone before `time` has passed.
fn gone_within(process: &mut dyn Closing, time: Duration) -> bool {
    let mut waited = Duration::ZERO;
    while waited < time {
        if !process.running() {
            return true;
        }
        process.wait(POLL);
        waited += POLL;
    }
    !process.running()
}
