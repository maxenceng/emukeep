//! The version of an Azahar build, read from the text of its binary without starting it.
//!
//! A release build writes its version into `scm_rev.cpp` twice, as `BUILD_VERSION` and
//! `BUILD_FULLNAME` (`src/common/scm_rev.cpp.in`): the bare release, `2127.1.1`, with no name
//! before it. A dev build holds the repository's name and a commit there, which is no version.
//! Up to 2124 the first release of a series is the bare number (`2124`), and so are its
//! pre-releases (`2124-rc1`). Other strings of a binary are
//! numbers too (`1.2.3`, `0100`), so a version here is one whose first number is a four-digit
//! release series from 2100 on.

use std::path::Path;

use crate::adapters::binary_version::{self, BuildName};
use crate::adapters::version::{Version, VersionScheme};

const NAME: BuildName = BuildName {
    prefix: "",
    suffix: "",
    scheme: VersionScheme::DottedPre,
    dotted: false,
    accepts: is_release_series,
};

/// Whether `text` starts with a release series, a four-digit number from 2100, as `2124`,
/// `2124-rc1` and `2127.1.1` do.
fn is_release_series(text: &str) -> bool {
    let series = text.split(['.', '-']).next().unwrap_or_default();
    series.len() == 4
        && series.bytes().all(|b| b.is_ascii_digit())
        && series
            .parse::<u32>()
            .is_ok_and(|n| (2100..3000).contains(&n))
}

/// The release the binary at `path` is, when it holds one release's name and no other.
pub(super) fn version_of(path: &Path) -> Option<Version> {
    binary_version::version_of(path, &NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(bytes: &[u8]) -> Option<Version> {
        binary_version::scan(bytes, &NAME)
    }

    fn version(text: &str) -> Option<Version> {
        VersionScheme::DottedPre.parse(text)
    }

    #[test]
    fn a_bare_release_between_nuls_is_the_version() {
        assert_eq!(
            scan(b"\0HEAD\x005f88522\0\x002026-12-13T16:20:12Z\x002127.1.1\x002127.1.1\0\0abc"),
            version("2127.1.1")
        );
        assert_eq!(scan(b"2127.0"), version("2127.0"));
        assert_eq!(scan(b"\0\x002124\0"), version("2124"));
        assert_eq!(scan(b"\0\x002126.1.2\0"), version("2126.1.2"));
    }

    #[test]
    fn a_pre_release_between_nuls_is_the_version() {
        // As Azahar 2128.0-alpha1's AppImage holds it, after its commit and build date.
        assert_eq!(
            scan(
                b"\0HEAD\x006d60f10\0\x002026-12-15T09:58:25Z\x002128.0-alpha1\x002128.0-alpha1\0"
            ),
            version("2128.0-alpha1")
        );
        assert_eq!(scan(b"\x002127.1-rc1\0"), version("2127.1-rc1"));
        // 2124's release candidates have no dot, as 2124 has none.
        assert_eq!(scan(b"\0\x002124-rc1\0"), version("2124-rc1"));
        assert_eq!(scan(b"\x002127.1.1-nightly\0"), None);
        assert_eq!(scan(b"\x002126-12-15\0"), None);
    }

    #[test]
    fn a_library_version_a_commit_and_two_releases_are_no_version() {
        assert_eq!(scan(b"\0libfoo 1.2.3\0"), None);
        assert_eq!(scan(b"\x001.2.3\0"), None);
        assert_eq!(scan(b"\x00212\0"), None);
        assert_eq!(scan(b"\x000100\0"), None);
        assert_eq!(scan(b"\0\x000000\0\x002024\0"), None);
        assert_eq!(scan(b"\0x2127.1.1\0"), None);
        assert_eq!(scan(b"\0Azahar 2127.1.1\0"), None);
        assert_eq!(scan(b"\x002127.1.1\x002126.2\0"), None);
        assert_eq!(scan(b""), None);
    }
}
