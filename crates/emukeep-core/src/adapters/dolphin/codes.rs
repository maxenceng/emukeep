//! Gecko and Action Replay codes in a game's `GameSettings` INI.
//!
//! A code is a `$Name` line and the lines under it, in the section `[Gecko]` or
//! `[ActionReplay]`; turning it on is the same `$Name` under `[Gecko_Enabled]` or
//! `[ActionReplay_Enabled]`, and `$Name` under `[Gecko_Disabled]` or `[ActionReplay_Disabled]`
//! turns it off whatever the enabled section says. A Gecko code's name is the text after `$` up
//! to a `[` that credits its author (`$60 fps [Ralf]` is the code `60 fps`), as Dolphin reads it.
//! These lines are not `key = value`, so they are edited as text, and the file is opened again
//! with the INI codec after.

use crate::adapters::inilines::{self, append, is_header};

/// A kind of code: the section codes are defined in, the one that turns a code on and the one
/// that turns it off.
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

/// One line of the file, with its section.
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

/// `text` without the `$name` lines of `section`; the section's header stays.
fn remove(text: &str, section: &str, code: &str) -> String {
    inilines::remove_lines(text, section, |line| name(section, line) == Some(code))
}

/// The name of the code a `$` line of `section` starts or lists, as Dolphin reads it.
fn name<'a>(section: &str, line: &'a str) -> Option<&'a str> {
    let rest = line.strip_prefix('$')?;
    let rest = if section == "Gecko" {
        rest.split('[').next().unwrap_or(rest)
    } else {
        rest
    };
    Some(rest.trim())
}

/// The names of the codes in `section`.
fn names<'a>(text: &'a str, section: &str) -> Vec<&'a str> {
    lines(text)
        .into_iter()
        .filter(|l| l.section == Some(section) && !is_header(l.text))
        .filter_map(|l| name(section, l.text))
        .collect()
}

/// The kind of the code called `name` that `text` defines, if any.
pub(super) fn code_section(text: &str, name: &str) -> Option<&'static Sections> {
    SECTIONS
        .iter()
        .find(|kind| names(text, kind.defined).contains(&name))
}

/// The codes of a content file's text, as (section, name, lines of the code including its `$Name` line).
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

/// `text` with every code of `content` (a content file's text) it does not have by name.
pub(super) fn place(text: &str, content: &str) -> String {
    let mut text = text.to_owned();
    for (section, name, body) in codes(content) {
        if !names(&text, section).contains(&name.as_str()) {
            text = append(&text, section, &body);
        }
    }
    text
}

/// `text` with `$name` in the section that turns a code of `kind` on, unless it is there, and no
/// longer in the one that turns it off, which Dolphin reads after it.
pub(super) fn enable(text: &str, kind: &Sections, name: &str) -> String {
    let text = remove(text, kind.disabled, name);
    if names(&text, kind.enabled).contains(&name) {
        return text;
    }
    append(&text, kind.enabled, &[format!("${name}")])
}

#[cfg(test)]
mod tests;
