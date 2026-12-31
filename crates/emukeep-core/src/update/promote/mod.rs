//! Promotion: an install's build replaced by the candidate `check-update` probed, with what it
//! replaced kept so it can be put back. A program build takes the install's own path in one
//! rename; the rollback store keeps one previous build per emulator, and `installed.toml` says
//! which build each emulator has. [`update_all`] is the run, in order: the candidate, its probe,
//! a config backup, the promotion, `apply` and the record.

mod backup;
mod flat_toml;
mod followed;
mod installed;
mod others;
mod outcome;
mod program;
mod rollback;
mod run;
mod schedule;
mod steps;
mod store;

pub use backup::{Backup, PruneRun};
pub use followed::{Refusal, age, followed};
pub use installed::{Installed, InstalledBuild, UNKNOWN};
pub use others::{
    HandledFlatpaks, InstalledApp, OtherFlatpaks, Withheld, handled_flatpaks, other_flatpaks,
};
pub use outcome::{Done, Outcome, UpdateReport};
pub use program::{promote_program, restore_program};
pub use rollback::rollback;
pub use run::{BACKUPS_KEPT, UpdateMachine, UpdateRequest, update_all};
pub use schedule::{SCHEDULE_DAYS, Schedule, install_timer};
pub use steps::{Age, Followed, Promotable, UpdateSteps};
pub use store::Store;
