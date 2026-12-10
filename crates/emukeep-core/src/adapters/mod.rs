//! The adapters context: what is known about each target's own files.
//!
//! So far it holds the [`codec`]s, which read and edit one config format in memory. Finding the
//! files on disk and choosing a codec for each logical file come with the adapters themselves.

pub mod codec;
pub mod version;
