use crate::adapters::inilines::{self, append, is_header};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Sections {
    pub defined: &'static str,
    enabled: &'static str,
    disabled: &'static str,
}

const SECTIONS: [Sections; 2] = [
    Sections {
        defined: "Gecko",
        enabled: "Gecko_Enabled",
        disabled: "Gecko_Disabled",
    },
    Sections {
        defined: "ActionReplay",
        enabled: "ActionReplay_Enabled",
        disabled: "ActionReplay_Disabled",
    },
];

struct Line<'a> {
    section: Option<&'a str>,
    text: &'a str,
}

fn lines(text: &str) -> Vec<Line<'_>> {
    let mut section = None;
    text.lines()
        .map(|line| {
            let trimmed = line.trim();
            if let Some(name) = trimmed.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                section = Some(name);
            }
            Line {
                section,
                text: line.trim_end_matches('\r'),
            }
        })
        .collect()
}

fn remove(text: &str, section: &str, code: &str) -> String {
    inilines::remove_lines(text, section, |line| name(section, line) == Some(code))
}

fn name<'a>(section: &str, line: &'a str) -> Option<&'a str> {
    let rest = line.strip_prefix('$')?;
    let rest = if section == "Gecko" {
        rest.split('[').next().unwrap_or(rest)
    } else {
        rest
    };
    Some(rest.trim())
}

fn names<'a>(text: &'a str, section: &str) -> Vec<&'a str> {
    lines(text)
        .into_iter()
        .filter(|l| l.section == Some(section) && !is_header(l.text))
        .filter_map(|l| name(section, l.text))
        .collect()
}

pub(super) fn code_section(text: &str, name: &str) -> Option<&'static Sections> {
    SECTIONS
        .iter()
        .find(|kind| names(text, kind.defined).contains(&name))
}

fn codes(content: &str) -> Vec<(&'static str, String, Vec<String>)> {
    let mut found: Vec<(&'static str, String, Vec<String>)> = Vec::new();
    for line in lines(content) {
        if is_header(line.text) {
            continue;
        }
        let Some(section) = SECTIONS
            .iter()
            .map(|kind| kind.defined)
            .find(|s| Some(*s) == line.section)
        else {
            continue;
        };
        if let Some(name) = name(section, line.text) {
            found.push((section, name.to_owned(), vec![line.text.to_owned()]));
        } else if let Some((s, _, body)) = found.last_mut()
            && *s == section
            && !line.text.trim().is_empty()
        {
            body.push(line.text.to_owned());
        }
    }
    found
}

pub(super) fn place(text: &str, content: &str) -> String {
    let mut text = text.to_owned();
    for (section, name, body) in codes(content) {
        if !names(&text, section).contains(&name.as_str()) {
            text = append(&text, section, &body);
        }
    }
    text
}

pub(super) fn enable(text: &str, kind: &Sections, name: &str) -> String {
    let text = remove(text, kind.disabled, name);
    if names(&text, kind.enabled).contains(&name) {
        return text;
    }
    append(&text, kind.enabled, &[format!("${name}")])
}

#[cfg(test)]
mod tests;
