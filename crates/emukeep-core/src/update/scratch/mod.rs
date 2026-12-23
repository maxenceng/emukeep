//! The scratch copy a probe runs on.

mod guard;
mod layout;
mod prepare;

pub use guard::Snapshot;
pub use layout::Layout;
pub use prepare::{Copy, Prepared, prepare};
