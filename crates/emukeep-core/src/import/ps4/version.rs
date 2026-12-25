//! An `APP_VER` (`01.09`), compared as numbers part by part: `01.10` is newer than `01.09`, and
//! `1.0` is `01.00`.

use std::cmp::Ordering;

/// The numbers of `text`, which is parts of digits joined by dots; why not when it is anything
/// else.
fn parts(text: &str) -> Result<Vec<u64>, String> {
    let unreadable = || format!("`{text}` is not a version (numbers joined by dots)");
    text.trim()
        .split('.')
        .map(|part| {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(unreadable());
            }
            part.parse().map_err(|_| unreadable())
        })
        .collect()
}

/// How the version `incoming` compares with `installed`, part by part, a part one lacks being 0.
pub(super) fn compare(incoming: &str, installed: &str) -> Result<Ordering, String> {
    let (incoming, installed) = (parts(incoming)?, parts(installed)?);
    for at in 0..incoming.len().max(installed.len()) {
        let order = incoming
            .get(at)
            .unwrap_or(&0)
            .cmp(installed.get(at).unwrap_or(&0));
        if order != Ordering::Equal {
            return Ok(order);
        }
    }
    Ok(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_compared_as_numbers_so_01_10_is_newer_than_01_09() {
        assert_eq!(compare("01.10", "01.09"), Ok(Ordering::Greater));
        assert_eq!(compare("01.09", "01.10"), Ok(Ordering::Less));
        assert_eq!(compare("02.00", "01.99"), Ok(Ordering::Greater));
    }

    #[test]
    fn the_same_version_written_differently_is_equal() {
        assert_eq!(compare("01.09", "1.9"), Ok(Ordering::Equal));
        assert_eq!(compare("01", "01.00"), Ok(Ordering::Equal));
        assert_eq!(compare("01.00.01", "01"), Ok(Ordering::Greater));
    }

    #[test]
    fn what_is_not_numbers_joined_by_dots_cannot_be_compared() {
        for text in ["", "1..2", "v1.0", "1.0a", "-1", "."] {
            let why = compare(text, "01.00").unwrap_err();
            assert!(why.contains("is not a version"), "{text}: {why}");
            assert!(compare("01.00", text).is_err(), "{text}");
        }
    }
}
