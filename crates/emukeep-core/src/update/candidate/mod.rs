//! A candidate build, fetched: the channel the intent names resolved to a release, its AppImage
//! downloaded into a cache, and the download verified against what the release publishes. A build
//! that does not verify is deleted and refused. Nothing here starts the build.

mod budget;
mod chosen;
mod fetch;
mod flathub;
mod http;
mod release;
mod source;
mod time;

pub use budget::{Budget, budget};
pub use chosen::{Candidate, Fetcher};
pub use fetch::{Failure, Fetched, Settings, fetch};
pub use flathub::{Flathub, Obtained};
pub use http::{Http, Reply};
pub(crate) use source::has_release;
pub use source::unknown_channel;
pub(crate) use time::utc;

#[cfg(test)]
mod tests;
