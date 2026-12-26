//! The machine a probe runs on: processes, inotify, the clock, and what `doctor` asks about the
//! tools a probe needs. The traits these implement are in `ports`.

mod flatpak;
mod http;
mod launcher;
mod polkit;
mod signals;
mod tools;
mod watcher;

pub use flatpak::{SystemFlatpak, Waits};
pub use http::SystemHttp;
pub use launcher::SystemLauncher;
pub use polkit::{PolkitAnswer, polkit_context};
pub use signals::{Passing, hand_back_signals};
pub use tools::{flatpak_version, free_space, gamescope_headless, ostree_available};
pub use watcher::SystemWatcher;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// SIGINT and SIGTERM, caught from now on so that a probe they stop still kills its build, removes
/// its scratch and puts the user's files back. Reading it says whether one came.
pub struct Interrupt(Arc<AtomicBool>);

impl Interrupt {
    /// Catches both signals. The reason, when one cannot be caught: a probe that could not be
    /// stopped cleanly is not started.
    pub fn catch() -> Result<Self, String> {
        let flag = Arc::new(AtomicBool::new(false));
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            signal_hook::flag::register(signal, Arc::clone(&flag))
                .map_err(|err| format!("signal {signal} cannot be caught: {err}"))?;
        }
        Ok(Self(flag))
    }

    pub fn came(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
