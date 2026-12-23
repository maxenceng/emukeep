//! What a probe needs of the machine, as seams: starting a build, watching a folder for a write,
//! and the clock. The real ones live in [`system`](super::system); the engine is tested with
//! fakes, so nothing starts a real emulator in a unit test.

use std::path::PathBuf;
use std::time::Duration;

/// How the build is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Variables set for it, in order.
    pub env: Vec<(String, String)>,
    /// Variables taken out of the environment it inherits.
    pub unset: Vec<String>,
    /// Where it runs.
    pub dir: PathBuf,
    /// Whether it runs on its own nested, headless display.
    pub display: Display,
    /// The Flatpak app the program starts, when it is `flatpak run`: the emulator is a process of
    /// the app's sandbox, found by `flatpak ps`, and not the program started.
    pub flatpak_app: Option<String>,
}

/// Where the build's window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// On a nested display of its own (`gamescope --backend headless`): no window of the user's.
    Nested,
    /// The build needs no display: it runs in the probe's own session.
    None,
}

/// How a build ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    /// Its exit code; `None` when a signal ended it.
    pub code: Option<i32>,
}

/// Starts builds.
pub trait Launcher {
    /// Starts the build. The reason, when it cannot be started.
    fn launch(&self, launch: &Launch) -> Result<Box<dyn Running>, String>;

    /// What the variables `names` are inside the sandbox the build would start in, without starting
    /// the build: `None` for one that is not set. For a Flatpak, which sets variables of its own,
    /// whether a redirect holds is a fact of the sandbox, and a build that is started anyway writes
    /// to the user's config.
    fn sandbox_env(&self, launch: &Launch, names: &[&str]) -> Result<Vec<Option<String>>, String>;
}

/// A build that was started.
pub trait Running {
    /// How it ended, once it has; `None` while it runs.
    fn exit(&mut self) -> Option<Exit>;

    /// Whether the emulator has a window that takes a close request.
    fn window_up(&mut self) -> bool;

    /// Sends `WM_DELETE_WINDOW` to the emulator's window, as its close button does; whether it
    /// had one.
    fn close_window(&mut self) -> bool;

    /// SIGTERM to the emulator itself: its own process, or for a Flatpak the descendant of the
    /// sandbox's child pid, never the process `flatpak run` became.
    fn terminate(&mut self);

    /// Ends everything the start made, without being asked to save.
    fn kill(&mut self);
}

/// Watches config files for a write to one of them.
pub trait Watcher {
    /// Starts watching `files` (which need not exist yet; a write to another file beside them does
    /// not count), before a build is started, so no write is missed.
    fn watch(&self, files: &[PathBuf]) -> Result<Box<dyn Watch>, String>;
}

/// A watch that was started.
pub trait Watch {
    /// Whether a file was written in a watched folder since the last call, waiting up to `within`
    /// for one.
    fn written(&mut self, within: Duration) -> bool;
}

/// Time, which a test does not wait for.
pub trait Clock {
    /// How long since the probe began.
    fn elapsed(&self) -> Duration;

    /// Lets `time` pass.
    fn sleep(&self, time: Duration);
}
