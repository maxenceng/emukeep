//! The version of an Eden build, read from the text of its binary without starting it.
//!
//! Eden's build writes `BUILD_FULLNAME` into `scm_rev.cpp` (`CMakeModules/GenerateSCMRev.cmake`):
//! the repository's name, a space, the build's version and a space, `Eden v0.2.1 ` for a release
//! tag. A dev or nightly build holds a commit hash and a branch instead (`Eden Nightly 3c303d6a1b-master `),
//! which is not a version. A string literal ends in a NUL, and what comes before it is the end of
//! another string (a NUL) or data that is not text: Eden 0.2.1's official AppImage puts the name
//! right after a table of addresses. So a version is such a name ending at a NUL with no printable
//! text glued to its front: text that only holds one (`xEden v0.2.1 `) is not.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use crate::adapters::version::{Version, VersionScheme};

/// The longest build name: `Eden v`, a version with a candidate and a space, with room. Only
/// that many bytes before a NUL are kept, with the byte before them.
const LONGEST: usize = 48;

/// The release the binary at `path` is, when it holds one release's name and no other.
pub(super) fn version_of(path: &Path) -> Option<Version> {
    scan(BufReader::with_capacity(64 * 1024, File::open(path).ok()?))
}

/// The release `reader` holds the name of. Two different releases are not one answer, so they
/// are none.
pub(super) fn scan(mut reader: impl Read) -> Option<Version> {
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
                if let Some(version) = release(&token) {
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
    if let Some(version) = release(&token) {
        found.insert(version);
    }
    let mut releases = found.into_iter();
    match (releases.next(), releases.next()) {
        (Some(version), None) => Some(version),
        _ => None,
    }
}

/// The release `text` ends with the name of, when it ends with `Eden <version> ` and what comes
/// before the name, if anything, is not printable text.
fn release(text: &[u8]) -> Option<Version> {
    let start = text.windows(5).rposition(|window| window == b"Eden ")?;
    if start
        .checked_sub(1)
        .is_some_and(|before| text[before].is_ascii_graphic() || text[before] == b' ')
    {
        return None;
    }
    let version = std::str::from_utf8(&text[start + 5..])
        .ok()?
        .strip_suffix(' ')?;
    VersionScheme::DottedRc.parse(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_text(bytes: &[u8]) -> Option<Version> {
        scan(bytes)
    }

    fn version(text: &str) -> Option<Version> {
        VersionScheme::DottedRc.parse(text)
    }

    #[test]
    fn a_release_name_between_nuls_is_the_version() {
        assert_eq!(
            scan_text(b"\0libfoo 1.2.3\0Eden v0.2.1 \0v0.2.1\0more\0"),
            version("0.2.1")
        );
        assert_eq!(scan_text(b"Eden 0.0.4-rc2 \0"), version("0.0.4-rc2"));
        assert_eq!(scan_text(b"\0\0Eden v0.2.1 "), version("0.2.1"));
    }

    #[test]
    fn a_dev_build_a_library_version_and_two_releases_are_no_version() {
        assert_eq!(scan_text(b"\0Eden Nightly 3c303d6a1b-master \0"), None);
        assert_eq!(scan_text(b"\0Eden 3c303d6a1b-master \0"), None);
        assert_eq!(scan_text(b"\0libfoo 1.2.3\0v0.2.1\0Eden\0"), None);
        assert_eq!(scan_text(b"\0xEden v0.2.1 \0Eden v0.2.1\0"), None);
        assert_eq!(scan_text(b"\0Eden v0.2.1 \0Eden v0.2.0 \0"), None);
        assert_eq!(scan_text(b""), None);
    }

    #[test]
    fn a_release_name_right_after_binary_data_is_the_version() {
        // Eden 0.2.1's official AppImage: the name follows a table of addresses, no NUL between.
        let mut bytes = b"\0".to_vec();
        bytes.extend(std::iter::repeat_n([0xcb_u8, 0xa4, 0x6b, 0xfe], 40).flatten());
        bytes.extend(b"Eden v0.2.1 \0\0\x0058c1e20ee5\0");
        assert_eq!(scan_text(&bytes), version("0.2.1"));
        assert_eq!(scan_text(b"\0\tEden v0.2.1 \0"), version("0.2.1"));
    }

    #[test]
    fn the_same_release_twice_is_one_answer() {
        assert_eq!(
            scan_text(b"\0Eden v0.2.1 \0Eden v0.2.1 \0"),
            version("0.2.1")
        );
    }
}
