//! The update context: `check-update` probes a candidate build on a scratch copy of the config and
//! says what becomes of the intent. It reads the intent's channel settings and the adapters'
//! builds, recipes and staging, and names no other context.

mod candidate;
mod check;
mod judge;
mod ports;
mod report;
mod run;
mod scratch;
mod system;

pub use candidate::{
    Budget, Candidate, Failure, Fetched, Fetcher, Http, Reply, Settings, budget, fetch,
    unknown_channel,
};
pub use check::{Request, check};
pub use judge::{Class, Facts, ReadBack, judge};
pub use ports::{Clock, Display, Exit, Launch, Launcher, Running, Watch, Watcher};
pub use report::{Added, Builds, Judged, Report, SCHEMA_VERSION, Verdict};
pub use run::{Ports, Ran, execute};
pub use scratch::{Copy, Layout, Prepared, Snapshot, prepare};
pub use system::{
    Interrupt, SystemClock, SystemHttp, SystemLauncher, SystemWatcher, flatpak_version, free_space,
    gamescope_headless,
};
