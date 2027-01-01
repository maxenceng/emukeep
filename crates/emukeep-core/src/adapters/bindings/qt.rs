use std::collections::BTreeMap;
use std::ops::Range;

use super::ini::{lines, unquoted};

pub(crate) struct Entry {
    pub key: String,
    pub value: Range<usize>,
}

pub(crate) fn controls(bytes: &[u8]) -> Vec<Entry> {
    let mut defaults: BTreeMap<String, bool> = BTreeMap::new();
    let mut entries: Vec<Entry> = Vec::new();
    for line in lines(bytes) {
        if line.section != "Controls" {
            continue;
        }
        if let Some(key) = line.key.strip_suffix("\\default") {
            let text = &bytes[line.value.clone()];
            defaults.insert(key.to_owned(), text == b"true");
        } else {
            entries.retain(|entry| entry.key != line.key);
            entries.push(Entry {
                value: unquoted(bytes, line.value),
                key: line.key,
            });
        }
    }
    entries.retain(|entry| !defaults.get(&entry.key).copied().unwrap_or(false));
    entries
}
