use crate::adapters::content::IniDialect;

fn header(line: &str) -> Option<&str> {
    let line = line.trim().strip_prefix('[')?;
    line.find(']').map(|close| line[..close].trim())
}

fn value_of(raw: &str) -> &str {
    let value = raw.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        return &value[1..value.len() - 1];
    }
    let end = value.find(['#', ';']).unwrap_or(value.len());
    value[..end].trim()
}

pub(super) fn values(text: &str, section: &str, key: &str) -> Vec<String> {
    let mut current = None;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') {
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

pub(super) fn first(text: &str, section: &str, key: &str) -> Option<String> {
    values(text, section, key).into_iter().next()
}

pub(super) fn written(value: &str) -> String {
    if value.contains(['#', ';']) {
        format!("\"{value}\"")
    } else {
        value.to_owned()
    }
}

pub(super) fn is_true(value: &str) -> bool {
    ["true", "yes", "on", "1", "enabled"]
        .iter()
        .any(|word| value.eq_ignore_ascii_case(word))
}

pub(super) struct Dialect;

impl IniDialect for Dialect {
    fn values(&self, text: &str, section: &str, key: &str) -> Vec<String> {
        values(text, section, key)
    }

    fn place_of(&self, _: &str, section: &str, key: &str) -> (String, String) {
        (section.to_owned(), key.to_owned())
    }
}

#[cfg(test)]
mod tests;
