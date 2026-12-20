//! Reading a RetroArch cfg for what it holds, as RetroArch's own reader does
//! (`libretro-common/file/config_file.c`): a line is `key = value`, the value quoted or not, a
//! `#` outside quotes starts a comment, and the first line with a key is the one that counts.
//! The codec edits a file; this only asks what a file says, of the text a run leaves.

use std::collections::BTreeMap;

/// Every key of `text` and its value, the first line of a key winning.
pub(super) fn pairs(text: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        found
            .entry(key.trim().to_owned())
            .or_insert_with(|| value_of(value.trim()));
    }
    found
}

fn value_of(raw: &str) -> String {
    match raw.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default().to_owned(),
        None => raw.split('#').next().unwrap_or_default().trim().to_owned(),
    }
}

/// The value of `key` in `text`.
pub(super) fn get(text: &str, key: &str) -> Option<String> {
    pairs(text).remove(key)
}

/// `key` as a boolean the way RetroArch reads one: `true` or `1`, `false` or `0`.
pub(super) fn flag(text: &str, key: &str) -> Option<bool> {
    match get(text, key)?.as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_quoted_or_not_and_the_first_line_of_a_key_counts() {
        let text = "a = \"1\"\nb = 2 # note\n# c = 3\nd = \"x # y\"\na = \"9\"\n";
        let held = pairs(text);
        assert_eq!(held["a"], "1");
        assert_eq!(held["b"], "2");
        assert!(!held.contains_key("c"));
        assert_eq!(held["d"], "x # y");
    }

    #[test]
    fn a_flag_is_true_or_one_false_or_zero_and_nothing_else() {
        let text = "a = \"true\"\nb = 0\nc = \"yes\"\n";
        assert_eq!(flag(text, "a"), Some(true));
        assert_eq!(flag(text, "b"), Some(false));
        assert_eq!(flag(text, "c"), None);
        assert_eq!(flag(text, "d"), None);
    }
}
