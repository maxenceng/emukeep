//! The version of a DuckStation build, read from the text of its binary without starting it.
//!
//! DuckStation's build writes two strings into `scmversion.cpp` (`gen_scmversion.sh`):
//! `g_scm_tag_str`, which is `git describe --dirty` (`0.1-13119-g77844bb79`, or `v0.1-12640` on a
//! release tag), and `g_scm_version_str`, which is the same without the hash. A compiler lays a
//! string literal out between two NULs, so a version is a string between NULs that is exactly
//! such a tag: text that only holds one (a library's `libfoo-0.1-2`) is not.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use crate::adapters::version::{Version, VersionScheme};

/// The longest build text: a `v`, the tag `0.1`, a dash, a count and a describe's hash, with room.
const LONGEST: usize = 48;

/// The build the binary at `path` is, when it holds one build's text and no other.
pub(super) fn version_of(path: &Path) -> Option<Version> {
    scan(BufReader::with_capacity(64 * 1024, File::open(path).ok()?))
}

/// The build `reader` holds the text of. Two different builds are not one answer, so they are
/// none.
pub(super) fn scan(mut reader: impl Read) -> Option<Version> {
    let mut found = BTreeSet::new();
    let mut token: Vec<u8> = Vec::new();
    let mut too_long = false;
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        for &byte in &chunk[..read] {
            if byte == 0 {
                if !too_long && let Some(version) = build(&token) {
                    found.insert(version);
                }
                token.clear();
                too_long = false;
            } else if token.len() < LONGEST {
                token.push(byte);
            } else {
                too_long = true;
            }
        }
    }
    let mut builds = found.into_iter();
    match (builds.next(), builds.next()) {
        (Some(version), None) => Some(version),
        _ => None,
    }
}

/// The build `text` is, when it is a describe of the tag `0.1` and nothing more.
fn build(text: &[u8]) -> Option<Version> {
    let text = std::str::from_utf8(text).ok()?;
    if !text.strip_prefix('v').unwrap_or(text).starts_with("0.1-") {
        return None;
    }
    VersionScheme::CommitsSinceTag.parse(text)
}
