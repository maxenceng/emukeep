//! Closing an emulator: a window close first, then SIGTERM to its process group four seconds
//! later, then SIGKILL four seconds after that. A fake process on a fake clock.

use std::time::Duration;

use emukeep_core::launch::{Closed, Closing, GRACE, close};

/// A process that exits `exits_after` into the run unless a signal it obeys arrives first.
struct Fake {
    now: Duration,
    has_window: bool,
    /// What ends it, and how long after the signal that does.
    obeys: Obeys,
    ends_at: Option<Duration>,
    sent: Vec<(&'static str, Duration)>,
}

#[derive(Clone, Copy)]
enum Obeys {
    Window(Duration),
    Term,
    OnlyKill,
}

impl Fake {
    fn new(has_window: bool, obeys: Obeys) -> Self {
        Self {
            now: Duration::ZERO,
            has_window,
            obeys,
            ends_at: None,
            sent: Vec::new(),
        }
    }
}

impl Closing for Fake {
    fn close_window(&mut self) -> bool {
        self.sent.push(("window", self.now));
        if self.has_window
            && let Obeys::Window(after) = self.obeys
        {
            self.ends_at = Some(self.now + after);
        }
        self.has_window
    }

    fn terminate(&mut self) {
        self.sent.push(("term", self.now));
        if matches!(self.obeys, Obeys::Term) {
            self.ends_at = Some(self.now);
        }
    }

    fn kill(&mut self) {
        self.sent.push(("kill", self.now));
        self.ends_at = Some(self.now);
    }

    fn running(&mut self) -> bool {
        self.ends_at.is_none_or(|end| self.now < end)
    }

    fn wait(&mut self, time: Duration) {
        self.now += time;
    }
}

const SECOND: Duration = Duration::from_secs(1);

fn names(fake: &Fake) -> Vec<&'static str> {
    fake.sent.iter().map(|(name, _)| *name).collect()
}

#[test]
fn the_grace_is_four_seconds() {
    assert_eq!(GRACE, Duration::from_secs(4));
}

#[test]
fn a_window_that_closes_in_time_is_all_that_is_sent() {
    let mut process = Fake::new(true, Obeys::Window(SECOND));

    let closed = close(&mut process);

    assert_eq!(closed, Closed::Window);
    assert_eq!(names(&process), ["window"]);
}

#[test]
fn a_window_still_open_four_seconds_later_is_followed_by_sigterm() {
    let mut process = Fake::new(true, Obeys::Term);

    let closed = close(&mut process);

    assert_eq!(closed, Closed::Terminated);
    assert_eq!(names(&process), ["window", "term"]);
    assert_eq!(process.sent[1].1, GRACE);
}

#[test]
fn a_window_that_closes_just_inside_the_grace_is_not_followed_by_sigterm() {
    let mut process = Fake::new(true, Obeys::Window(GRACE - Duration::from_millis(100)));

    assert_eq!(close(&mut process), Closed::Window);
    assert_eq!(names(&process), ["window"]);
}

#[test]
fn a_window_that_closes_only_at_the_grace_is_followed_by_sigterm() {
    let mut process = Fake::new(true, Obeys::Window(GRACE + Duration::from_millis(100)));

    assert_eq!(close(&mut process), Closed::Terminated);
    assert_eq!(names(&process), ["window", "term"]);
}

#[test]
fn an_emulator_with_no_window_gets_sigterm_at_once() {
    let mut process = Fake::new(false, Obeys::Term);

    let closed = close(&mut process);

    assert_eq!(closed, Closed::Terminated);
    assert_eq!(names(&process), ["window", "term"]);
    assert_eq!(process.sent[1].1, Duration::ZERO);
}

#[test]
fn an_emulator_that_ignores_sigterm_is_killed_four_seconds_after_it() {
    let mut process = Fake::new(true, Obeys::OnlyKill);

    let closed = close(&mut process);

    assert_eq!(closed, Closed::Killed);
    assert_eq!(names(&process), ["window", "term", "kill"]);
    assert_eq!(process.sent[1].1, GRACE);
    assert_eq!(process.sent[2].1, GRACE * 2);
}

#[test]
fn an_emulator_that_has_already_gone_is_sent_nothing_after_the_window() {
    let mut process = Fake::new(true, Obeys::Window(Duration::ZERO));

    assert_eq!(close(&mut process), Closed::Window);
    assert_eq!(names(&process), ["window"]);
}
