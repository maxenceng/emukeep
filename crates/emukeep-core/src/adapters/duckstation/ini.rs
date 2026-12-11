//! Reading DuckStation's INI files the way DuckStation does (`INISettingsInterface::LoadFromString`,
//! which has no SimpleIni in it since build 10920): a line is trimmed, a line starting with `#` or
//! `;` is a comment, `[name]` opens a section, and `key = value` is split at the first `=`. A
//! section and a key are compared as they are written, with their case, since build 10939. A value
//! ends at a `#` or a `;` unless the whole value is in double quotes, which are not part of it. A
//! key may be on several lines, and its values are read in order.

use crate::adapters::content::IniDialect;

/// The section a line opens, as DuckStation names it: the text between `[` and the first `]`.
fn header(line: &str) -> Option<&str> {
    let line = line.trim().strip_prefix('[')?;
    line.find(']').map(|close| line[..close].trim())
}

/// A value as DuckStation reads it (`StripValueComment`).
fn value_of(raw: &str) -> &str {
    let value = raw.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        return &value[1..value.len() - 1];
    }
    let end = value.find(['#', ';']).unwrap_or(value.len());
    value[..end].trim()
}

/// The values `key` of `section` has, as text: one for each line it is on, in order.
pub(super) fn values(text: &str, section: &str, key: &str) -> Vec<String> {
    let mut current = None;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') {
            // A line that opens a section and never closes it is skipped, as DuckStation does:
            // the lines after it stay in the section before.
            if let Some(name) = header(line) {
                current = Some(name);
            }
            continue;
        }
        let Some((name, raw)) = line.split_once('=') else {
            continue;
        };
        if current == Some(section) && name.trim() == key {
            found.push(value_of(raw).to_owned());
        }
    }
    found
}

/// The first value `key` of `section` has, which is the one DuckStation reads for a single value.
pub(super) fn first(text: &str, section: &str, key: &str) -> Option<String> {
    values(text, section, key).into_iter().next()
}

/// A value written so that DuckStation reads it back whole: in quotes when it holds a `#` or a
/// `;`, which end a value that is not quoted (`SaveSection` quotes them the same way).
pub(super) fn written(value: &str) -> String {
    if value.contains(['#', ';']) {
        format!("\"{value}\"")
    } else {
        value.to_owned()
    }
}

/// Whether `value` is a true boolean for DuckStation (`StringUtil::FromChars<bool>`).
pub(super) fn is_true(value: &str) -> bool {
    ["true", "yes", "on", "1", "enabled"]
        .iter()
        .any(|word| value.eq_ignore_ascii_case(word))
}

/// DuckStation's reading of its INI files, for what the content adapters share.
pub(super) struct Dialect;

impl IniDialect for Dialect {
    fn values(&self, text: &str, section: &str, key: &str) -> Vec<String> {
        values(text, section, key)
    }

    /// A section is found by its exact name, so it is written as given.
    fn place_of(&self, _: &str, section: &str, key: &str) -> (String, String) {
        (section.to_owned(), key.to_owned())
    }
}

#[cfg(test)]
mod tests;
