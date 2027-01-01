use std::collections::BTreeMap;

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

pub(super) fn get(text: &str, key: &str) -> Option<String> {
    pairs(text).remove(key)
}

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
