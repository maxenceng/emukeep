//! The import pass: one sweep over the watch folders that settles, extracts and imports each item.

mod lock;
mod names;
mod settle;

pub use lock::Lock;
