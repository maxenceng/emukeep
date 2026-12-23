//! The machine a probe runs on: processes, inotify, the clock, and what `doctor` asks about the
//! tools a probe needs. The traits these implement are in `ports`.

mod http;
mod launcher;
mod tools;
mod watcher;

pub use http::SystemHttp;
pub use launcher::SystemLauncher;
pub use tools::{flatpak_version, free_space, gamescope_headless};
pub use watcher::SystemWatcher;

use std::time::{Duration, Instant};

use super::ports::Clock;

/// The real clock.
pub struct SystemClock {
    began: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            began: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn elapsed(&self) -> Duration {
        self.began.elapsed()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}
