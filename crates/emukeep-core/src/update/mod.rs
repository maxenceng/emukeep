//! The update context: `check-update` probes a candidate build on a scratch copy of the config and
//! says what becomes of the intent. It reads the intent's channel settings and the adapters'
//! builds, recipes and staging, and names no other context.

mod judge;
mod report;
mod scratch;

pub use judge::{Class, Facts, ReadBack, judge};
pub use report::{Added, Builds, Judged, Report, SCHEMA_VERSION, Verdict};
pub use scratch::Layout;
