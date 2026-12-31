//! The update context: `check-update` probes a candidate build on a scratch copy of the config and
//! says what becomes of the intent. It reads the intent's channel settings and the adapters'
//! builds, recipes and staging, and names no other context.

mod candidate;
mod check;
mod flatpak;
mod judge;
mod ports;
mod promote;
mod report;
mod run;
mod runtime;
mod scratch;
mod start;
mod system;

pub use candidate::{
    Budget, Candidate, Failure, Fetched, Fetcher, Flathub, Http, Obtained, Reply, Settings, budget,
    fetch, unknown_channel,
};
pub use check::{Request, check};
pub use flatpak::{Flatpak, Lookup, REMOTE, Remote};
pub use judge::{Class, Facts, ReadBack, judge};
pub use ports::{Clock, Display, Exit, Launch, Launcher, Running, Watch, Watcher};
pub use promote::{
    Age, BACKUPS_KEPT, Backup, Done, Followed, HandledFlatpaks, Installed, InstalledApp,
    InstalledBuild, OtherFlatpaks, Outcome, Promotable, PruneRun, Refusal, SCHEDULE_DAYS, Schedule,
    Store, UNKNOWN, UpdateMachine, UpdateReport, UpdateRequest, UpdateSteps, Withheld, age,
    followed, handled_flatpaks, install_timer, other_flatpaks, promote_program, restore_program,
    rollback, update_all,
};
pub use report::{Added, Builds, Judged, Report, SCHEMA_VERSION, Verdict};
pub use run::{Ports, Ran, Wording, execute, execute_as};
pub use runtime::size_text;
pub use scratch::{Copy, Layout, Prepared, Snapshot, prepare};
pub use system::{
    Interrupt, Passing, PolkitAnswer, SystemClock, SystemFlatpak, SystemHttp, SystemLauncher,
    SystemWatcher, Waits, flatpak_version, free_space, gamescope_headless, hand_back_signals,
    ostree_available, polkit_context,
};
