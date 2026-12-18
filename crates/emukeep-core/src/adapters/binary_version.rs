//! The version of a build, read from the text of its binary without starting it.
//!
//! A build writes its name and version into the binary as one string literal (Eden's
//! `BUILD_FULLNAME`, Cemu's `BUILD_VERSION_WITH_NAME_STRING`), which ends in a NUL. What
//! comes before it is the end of another string (a NUL) or data that is not text: Eden 0.2.1's
//! official AppImage puts the name right after a table of addresses. So a version is such a name
//! ending at a NUL with no printable text glued to its front: text that only holds one
//! (`xEden v0.2.1 `) is not.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use super::version::{Version, VersionScheme};

/// How a build names itself: `<prefix><version><suffix>`, as one string of the binary.
#[derive(Debug, Clone, Copy)]
pub(super) struct BuildName {
    pub prefix: &'static str,
    pub suffix: &'static str,
    /// How the version in the string is read; a string that is not a version in it is not a name.
    pub scheme: VersionScheme,
    /// Whether a version has a dot in it, so a build that names its commit by digits alone is
    /// not taken for a release.
    pub dotted: bool,
    /// Whether the version text has the shape this target's releases have. With no prefix the
    /// name is a string of only a version, which many libraries hold too: Azahar's `2127.1.1`.
    pub accepts: fn(&str) -> bool,
}

/// Any version text: for a name whose prefix already says whose it is.
pub(super) fn any(_: &str) -> bool {
    true
}

/// The longest string kept before a NUL, with room for the longest build name. Only that many
/// bytes before a NUL are kept, with the byte before them.
const LONGEST: usize = 48;

/// The release the binary at `path` is, when it holds one release's name and no other.
pub(super) fn version_of(path: &Path, name: &BuildName) -> Option<Version> {
    scan(
        BufReader::with_capacity(64 * 1024, File::open(path).ok()?),
        name,
    )
}

/// The release `reader` holds the name of. Two different releases are not one answer, so they
/// are none.
pub(super) fn scan(mut reader: impl Read, name: &BuildName) -> Option<Version> {
    let mut found = BTreeSet::new();
    let mut token: Vec<u8> = Vec::with_capacity(4 * LONGEST);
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
                if let Some(version) = release(&token, name) {
                    found.insert(version);
                }
                token.clear();
            } else {
                if token.len() == 4 * LONGEST {
                    // Only the tail can hold a name ending at the next NUL.
                    token.drain(..3 * LONGEST);
                }
                token.push(byte);
            }
        }
    }
    // A string at the very end of the file has no NUL after it.
    if let Some(version) = release(&token, name) {
        found.insert(version);
    }
    let mut releases = found.into_iter();
    match (releases.next(), releases.next()) {
        (Some(version), None) => Some(version),
        _ => None,
    }
}

/// The release `text` ends with the name of, when it ends with `<prefix><version><suffix>` and
/// what comes before the name, if anything, is not printable text.
fn release(text: &[u8], name: &BuildName) -> Option<Version> {
    let prefix = name.prefix.as_bytes();
    // Without a prefix the name is the whole string, which starts where the last NUL ended.
    let start = if prefix.is_empty() {
        0
    } else {
        text.windows(prefix.len())
            .rposition(|window| window == prefix)?
    };
    if start
        .checked_sub(1)
        .is_some_and(|before| text[before].is_ascii_graphic() || text[before] == b' ')
    {
        return None;
    }
    let version = std::str::from_utf8(&text[start + prefix.len()..])
        .ok()?
        .strip_suffix(name.suffix)?;
    if (name.dotted && !version.contains('.')) || !(name.accepts)(version) {
        return None;
    }
    name.scheme.parse(version)
}
