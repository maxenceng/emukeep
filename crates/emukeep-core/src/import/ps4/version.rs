use crate::import::swap::Version;

pub(super) fn version(text: &str) -> Result<Version, String> {
    Ok(Version::new(parts(text)?, text))
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn newer(one: &str, other: &str) -> bool {
        let read = |text| version(text).expect("a version");
        read(one).is_newer_than(&read(other))
    }

    #[test]
    fn parts_are_compared_as_numbers_so_01_10_is_newer_than_01_09() {
        assert!(newer("01.10", "01.09"));
        assert!(!newer("01.09", "01.10"));
        assert!(newer("02.00", "01.99"));
    }

    #[test]
    fn the_same_version_written_differently_is_newer_on_neither_side() {
        for (one, other) in [("01.09", "1.9"), ("01", "01.00")] {
            assert!(!newer(one, other) && !newer(other, one), "{one} {other}");
        }
        assert!(newer("01.00.01", "01"));
    }

    #[test]
    fn what_is_not_numbers_joined_by_dots_is_no_version() {
        for text in ["", "1..2", "v1.0", "1.0a", "-1", "."] {
            let why = version(text).expect_err("refused");
            assert!(why.contains("is not a version"), "{text}: {why}");
        }
    }
}
