use std::path::Path;

use crate::adapters::binary_version::{self, BuildName};
use crate::adapters::version::{Version, VersionScheme};

const NAME: BuildName = BuildName {
    prefix: "Cemu ",
    suffix: "",
    scheme: VersionScheme::Dotted,
    dotted: true,
    accepts: binary_version::any,
};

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
        VersionScheme::Dotted.parse(text)
    }

    #[test]
    fn the_name_between_nuls_is_the_version() {
        assert_eq!(
            scan(b"--- Init {} ----\0Cemu 2.6\0Init Wii U memory space\0"),
            version("2.6")
        );
        assert_eq!(scan(b"Cemu 2.6"), version("2.6"), "at the end of the file");
        assert_eq!(scan(b"\0Cemu 2.6.1\0"), version("2.6.1"));
    }

    #[test]
    fn a_sentence_that_starts_with_the_name_a_commit_hash_and_two_releases_are_no_version() {
        assert_eq!(scan(b"\0Cemu 1.25.0 or above are supported\0"), None);
        assert_eq!(scan(b"\0Cemu 3c303d6a1b\0"), None);
        assert_eq!(scan(b"\0Cemu 1234567\0"), None, "a hash of digits only");
        assert_eq!(scan(b"\0xCemu 2.6\0"), None);
        assert_eq!(scan(b"\0Cemu 2.6\0Cemu 2.5\0"), None);
        assert_eq!(scan(b""), None);
    }

    #[test]
    fn the_same_release_twice_is_one_answer() {
        assert_eq!(scan(b"\0Cemu 2.6\0Cemu 2.6\0"), version("2.6"));
    }
}
