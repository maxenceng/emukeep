//! The version of a RetroArch build, read from the text of its binary without starting it.
//!
//! RetroArch prints its capabilities, among them `[INFO] Version: <PACKAGE_VERSION>`, followed by
//! a line of its own (`[INFO] Git:` or `[INFO] Built:`), from one format string (`retroarch.c`,
//! the `RARCH_LOG_OUTPUT` of the capabilities), so the binary holds the version between those.
//! The format string is inside a longer one, so what is read is not a string of its own but the
//! text between the two markers. Another version in the binary (the Qt build's user agent, a
//! library's) is not read: only this one.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::adapters::version::{Version, VersionScheme};

const BEFORE: &[u8] = b"[INFO] Version: ";
const AFTER: &[u8] = b"\n[INFO] ";

/// The release the binary at `path` is, when it holds one release's name and no other.
pub(super) fn version_of(path: &Path) -> Option<Version> {
    scan(&fs::read(path).ok()?)
}

/// The release `bytes` hold the capabilities line of. Two different releases are not one answer,
/// so they are none.
pub(super) fn scan(bytes: &[u8]) -> Option<Version> {
    let mut found = BTreeSet::new();
    let mut from = 0;
    while let Some(at) = find(&bytes[from..], BEFORE) {
        let start = from + at + BEFORE.len();
        from = start;
        let tail = &bytes[start..bytes.len().min(start + 32)];
        let Some(end) = find(tail, AFTER) else {
            continue;
        };
        if let Some(version) = std::str::from_utf8(&tail[..end])
            .ok()
            .filter(|text| text.contains('.'))
            .and_then(|text| VersionScheme::Dotted.parse(text))
        {
            found.insert(version);
        }
    }
    let mut releases = found.into_iter();
    match (releases.next(), releases.next()) {
        (Some(version), None) => Some(version),
        _ => None,
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Option<Version> {
        VersionScheme::Dotted.parse(text)
    }

    #[test]
    fn the_version_between_the_markers_of_the_capabilities_text_is_the_build() {
        assert_eq!(
            scan(b"\0%s: %s\n[INFO] Version: 1.22.2\n[INFO] Git: %s\n[INFO] Built: %s\n\0"),
            version("1.22.2")
        );
        assert_eq!(
            scan(b"x[INFO] Version: 1.20.0\n[INFO] Built: Nov 11 2011\n"),
            version("1.20.0"),
            "the build without a git version"
        );
    }

    #[test]
    fn the_same_text_twice_is_one_answer_and_two_releases_none() {
        let once = b"[INFO] Version: 1.21.0\n[INFO] Git: x\n";
        assert_eq!(scan(&[&once[..], b"\0", once].concat()), version("1.21.0"));
        assert_eq!(
            scan(b"[INFO] Version: 1.21.0\n[INFO] Git: x\0[INFO] Version: 1.20.0\n[INFO] Git: x"),
            None
        );
    }

    #[test]
    fn other_versions_and_a_text_that_is_no_version_are_none() {
        assert_eq!(scan(b"\0RetroArch-WIMP/1.22.2\0"), None);
        assert_eq!(scan(b"[INFO] Version: %s\n[INFO] Git: x"), None);
        assert_eq!(scan(b"[INFO] Version: 1.22.2"), None, "no line after it");
        assert_eq!(scan(b"[INFO] Version: 1.22.2-rc\n[INFO] Git: x"), None);
        assert_eq!(scan(b"[INFO] Version: 1234\n[INFO] Git: x"), None);
        assert_eq!(scan(b""), None);
    }
}
