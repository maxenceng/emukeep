use crate::adapters::content::IniDialect;

pub(super) struct Dialect;

impl IniDialect for Dialect {
    fn values(&self, text: &str, section: &str, key: &str) -> Vec<String> {
        values(text, section, key).map(str::to_owned).collect()
    }

    fn place_of(&self, text: &str, section: &str, key: &str) -> (String, String) {
        place_of(text, section, key)
    }
}

struct Entry<'a> {
    section: &'a str,
    key: &'a str,
    value: &'a str,
}

fn header(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']')
}

fn entries<'a>(text: &'a str, section: &'a str) -> impl Iterator<Item = Entry<'a>> {
    let mut current = "";
    text.lines().filter_map(move |line| {
        if let Some(name) = header(line) {
            current = name;
            return None;
        }
        let (key, value) = line.split_once('=')?;
        current.eq_ignore_ascii_case(section).then(|| Entry {
            section: current,
            key: key.trim(),
            value: value.trim(),
        })
    })
}

pub(super) fn values<'a>(
    text: &'a str,
    section: &'a str,
    key: &'a str,
) -> impl Iterator<Item = &'a str> {
    entries(text, section)
        .filter(move |entry| entry.key.eq_ignore_ascii_case(key))
        .map(|entry| entry.value)
}

pub(super) fn spellings(text: &str, section: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for name in text.lines().filter_map(header) {
        if name.eq_ignore_ascii_case(section) && !found.iter().any(|known| known == name) {
            found.push(name.to_owned());
        }
    }
    found
}

pub(super) fn place_of(text: &str, section: &str, key: &str) -> (String, String) {
    if let Some(entry) = entries(text, section).find(|entry| entry.key.eq_ignore_ascii_case(key)) {
        return (entry.section.to_owned(), entry.key.to_owned());
    }
    let section = spellings(text, section)
        .into_iter()
        .next()
        .unwrap_or_else(|| section.to_owned());
    (section, key.to_owned())
}

pub(super) fn is_entry(line: &str, key: &str, value: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(found, held)| found.trim().eq_ignore_ascii_case(key) && held.trim() == value)
}

#[cfg(test)]
mod tests {
    use super::{is_entry, place_of, spellings, values};

    const TEXT: &str =
        "[patches]\r\nenable = A\r\n[Other]\r\nEnable = X\r\n[Patches]\r\nEnable = B=C\r\n";

    #[test]
    fn values_come_from_every_section_of_the_name_whatever_its_case() {
        let found: Vec<_> = values(TEXT, "Patches", "Enable").collect();
        assert_eq!(found, ["A", "B=C"]);
        assert_eq!(values(TEXT, "Cheats", "Enable").count(), 0);
    }

    #[test]
    fn a_name_is_written_as_the_file_spells_it() {
        let names = |section: &str, key: &str| (section.to_owned(), key.to_owned());
        assert_eq!(spellings(TEXT, "PATCHES"), ["patches", "Patches"]);
        assert_eq!(
            place_of(TEXT, "Patches", "Enable"),
            names("patches", "enable")
        );
        assert_eq!(place_of(TEXT, "OTHER", "New"), names("Other", "New"));
        assert_eq!(place_of(TEXT, "Cheats", "New"), names("Cheats", "New"));
    }

    #[test]
    fn a_value_is_compared_with_its_case() {
        assert!(is_entry("disable=60 fps", "Disable", "60 fps"));
        assert!(!is_entry("Disable = 60 FPS", "Disable", "60 fps"));
        assert!(!is_entry("; Disable = 60 fps", "Disable", "60 fps"));
    }
}
