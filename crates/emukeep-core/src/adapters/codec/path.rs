//! Section paths of the nested formats: `/`-separated names, `~1` for `/`, `~0` for `~`.

/// The names of a section path; `None` and the empty path are the top level.
pub(super) fn segments(section: Option<&str>) -> Vec<String> {
    match section {
        None | Some("") => Vec::new(),
        Some(path) => path
            .split('/')
            .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
            .collect(),
    }
}

/// The section path that names `names` one inside the next: each name escaped, `/` and `~`
/// included, so a patch called `HD 16/9` is one segment.
pub(in crate::adapters) fn join(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| name.replace('~', "~0").replace('/', "~1"))
        .collect::<Vec<_>>()
        .join("/")
}

/// The array position a segment names, when it is all digits.
pub(super) fn index(segment: &str) -> Option<usize> {
    if segment.is_empty() || !segment.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    segment.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_level_has_no_segments() {
        assert!(segments(None).is_empty());
        assert!(segments(Some("")).is_empty());
    }

    #[test]
    fn escapes_are_undone_in_the_right_order() {
        assert_eq!(segments(Some("a~1b/c~0d/~01")), ["a/b", "c~d", "~1"]);
    }

    #[test]
    fn a_joined_path_is_read_back_into_the_names_it_was_made_of() {
        let names = ["PPU-1", "HD 16/9", "a~b", "01.00"];
        assert_eq!(segments(Some(&join(&names))), names);
    }

    #[test]
    fn only_digits_are_an_index() {
        assert_eq!(index("12"), Some(12));
        assert_eq!(index("1a"), None);
        assert_eq!(index(""), None);
    }
}
