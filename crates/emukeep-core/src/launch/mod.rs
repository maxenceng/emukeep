//! The launch context: starting an emulator the way the user set it up.

mod close;
mod combo;
mod game;
mod hook;
mod log;

pub use close::{Closed, Closing, GRACE, close};
pub use combo::{Button, Combo, HOLD};
pub use game::{
    Entries, GameEntries, Invocation, Matched, Start, glob_matches, invocation, match_game,
};
pub use hook::{HOOK_TIMEOUT, HookEnd, Hooks, SystemHooks};
pub use log::{CAP, Level, Log, log_path};
