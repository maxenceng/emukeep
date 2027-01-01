use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::adapters::version::{Version, VersionScheme};

const BEFORE: &[u8] = b"[INFO] Version: ";
const AFTER: &[u8] = b"\n[INFO] ";

pub(super) fn version_of(path: &Path) -> Option<Version> {
    scan(&fs::read(path).ok()?)
}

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
