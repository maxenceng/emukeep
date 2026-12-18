//! The version of an Eden build, read from the text of its binary without starting it.
//!
//! Eden's build writes `BUILD_FULLNAME` into `scm_rev.cpp` (`CMakeModules/GenerateSCMRev.cmake`):
//! the repository's name, a space, the build's version and a space, `Eden v0.2.1 ` for a release
//! tag. A dev or nightly build holds a commit hash and a branch instead (`Eden Nightly 3c303d6a1b-master `),
//! which is not a version.

use std::path::Path;

use crate::adapters::binary_version::{self, BuildName};
use crate::adapters::version::{Version, VersionScheme};

const NAME: BuildName = BuildName {
    prefix: "Eden ",
    suffix: " ",
    scheme: VersionScheme::DottedRc,
    dotted: true,
    accepts: binary_version::any,
};

/// The release the binary at `path` is, when it holds one release's name and no other.
pub(super) fn version_of(path: &Path) -> Option<Version> {
    binary_version::version_of(path, &NAME)
}

/// The release `reader` holds the name of.
#[cfg(test)]
pub(super) fn scan(reader: impl std::io::Read) -> Option<Version> {
    binary_version::scan(reader, &NAME)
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
