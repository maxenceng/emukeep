//! The launch context: starting an emulator the way the user set it up.

mod close;
mod combo;
mod evdev;
mod game;
mod hook;
mod log;
mod parent;
mod run;

pub use crate::procs::tree_pids;
pub use crate::x11::{SystemWindows, Windows};
pub use close::{Closed, Closing, GRACE, close};
pub use combo::{Button, Combo, HOLD};
pub use evdev::{Evdev, PadEvent, Pads};
pub use game::{
    Entries, GameEntries, GameMatch, Invocation, StartCommand, glob_matches, invocation, match_game,
};
pub use hook::{HOOK_TIMEOUT, HookEnd, Hooks, SystemHooks};
pub use log::{CAP, Level, Log, log_path};
pub use parent::{Machine as ParentMachine, hand_over, supervise};
pub use run::{
    Decision, Launching, Request, Running, SANDBOX_LISTING_ENDS, Steps, TargetEntries, prepare,
    rom_of,
};
