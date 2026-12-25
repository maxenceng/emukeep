//! What an incoming title means for the one installed: a title is told by its id, and a newer
//! version replaces an older one.

use std::cmp::Ordering;

/// How an incoming version stands to what is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Against {
    /// The incoming one is newer than the installed one, which had this version.
    Newer(u32),
    /// The same version is installed.
    Same,
    /// A newer version is installed, which had this version.
    Older(u32),
}

/// Judges `incoming` against the `installed` version.
pub(super) fn against(incoming: u32, installed: u32) -> Against {
    match incoming.cmp(&installed) {
        Ordering::Greater => Against::Newer(installed),
        Ordering::Equal => Against::Same,
        Ordering::Less => Against::Older(installed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_judged_as_a_number_against_the_installed_one() {
        assert_eq!(against(10, 9), Against::Newer(9));
        assert_eq!(against(9, 9), Against::Same);
        assert_eq!(against(9, 10), Against::Older(10));
    }
}
