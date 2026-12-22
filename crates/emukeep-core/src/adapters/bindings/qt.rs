//! The entries of a Qt config's `[Controls]` section, as Qt reads them.
//!
//! Qt writes `key\default=true` beside a key to say the default is what is used and the value
//! written is not, so an entry whose `\default` is true is left out here.

use std::collections::BTreeMap;
use std::ops::Range;

use super::ini::{lines, unquoted};

/// One entry that holds a value of its own.
pub(crate) struct Entry {
    pub key: String,
    /// The value's bytes, without the quotes Qt puts around one that holds a comma.
    pub value: Range<usize>,
}

/// The entries of `[Controls]` that are not at their default. A repeated key keeps its last
/// line, as Qt does.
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
