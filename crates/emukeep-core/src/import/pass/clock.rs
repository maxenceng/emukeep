//! The time a pass waits on, as a seam so a test can run hours in no time.

use std::time::{Duration, SystemTime};

/// What a pass reads of time.
pub trait Clock {
    fn now(&self) -> SystemTime;

    /// Waits `time`.
    fn sleep(&self, time: Duration);
}

/// The real clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}
