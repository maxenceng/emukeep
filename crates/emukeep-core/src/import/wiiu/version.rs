//! What an incoming title means for the one installed: a title is told by its id, and a newer
//! version replaces an older one.

use std::cmp::Ordering;

/// How an incoming version stands to what is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Against {
    /// Nothing is installed.
    Fresh,
    /// The incoming one is newer than the installed one, which had this version.
    Newer(u32),
    /// The same version is installed.
    Same,
    /// A newer version is installed, which had this version.
    Older(u32),
}

/// Judges `incoming` against `installed`, none when nothing is.
pub(super) fn against(incoming: u32, installed: Option<u32>) -> Against {
    match installed.map(|installed| (incoming.cmp(&installed), installed)) {
        None => Against::Fresh,
        Some((Ordering::Greater, installed)) => Against::Newer(installed),
        Some((Ordering::Equal, _)) => Against::Same,
        Some((Ordering::Less, installed)) => Against::Older(installed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_judged_as_a_number_against_the_installed_one() {
        assert_eq!(against(5, None), Against::Fresh);
        assert_eq!(against(10, Some(9)), Against::Newer(9));
        assert_eq!(against(9, Some(9)), Against::Same);
        assert_eq!(against(9, Some(10)), Against::Older(10));
    }
}
