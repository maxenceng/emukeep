//! Gecko and Action Replay codes in a game's `GameSettings` INI.
//!
//! A code is a `$Name` line and the lines under it, in the section `[Gecko]` or
//! `[ActionReplay]`; turning it on is the same `$Name` under `[Gecko_Enabled]` or
//! `[ActionReplay_Enabled]`. These lines are not `key = value`, so they are edited as text, and
//! the file is opened again with the INI codec after.

/// The sections codes are defined in, and the section that turns each on.
pub(super) const SECTIONS: [(&str, &str); 2] = [
    ("Gecko", "Gecko_Enabled"),
    ("ActionReplay", "ActionReplay_Enabled"),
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

fn is_header(line: &str) -> bool {
    line.trim().starts_with('[') && line.trim().ends_with(']')
}

/// The names of the codes in `section`.
fn names<'a>(text: &'a str, section: &str) -> Vec<&'a str> {
    lines(text)
        .into_iter()
        .filter(|l| l.section == Some(section) && !is_header(l.text))
        .filter_map(|l| l.text.strip_prefix('$'))
        .collect()
}

/// The section of `SECTIONS` that defines a code called `name`, if any.
pub(super) fn code_section(text: &str, name: &str) -> Option<&'static str> {
    SECTIONS
        .iter()
        .map(|(defined, _)| *defined)
        .find(|section| names(text, section).contains(&name))
}

/// `text` with `new` lines at the end of `section`, after its last line that is not blank. The
/// section is added at the end of the file when it is not there.
fn append(text: &str, section: &str, new: &[String]) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let existing: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out: Vec<String> = existing.iter().map(|l| (*l).to_owned()).collect();
    let mut in_section = false;
    let mut insert_at = None;
    for (ix, line) in existing.iter().enumerate() {
        let body = line.trim_end_matches(['\r', '\n']);
        if is_header(body) {
            in_section = body.trim() == format!("[{section}]");
            if in_section {
                insert_at = Some(ix + 1);
            }
        } else if in_section && !body.trim().is_empty() {
            insert_at = Some(ix + 1);
        }
    }
    let added: Vec<String> = new.iter().map(|l| format!("{l}{eol}")).collect();
    match insert_at {
        Some(at) => {
            // The line before the insertion may be the file's last, with no line break.
            if !out[at - 1].ends_with('\n') {
                out[at - 1].push_str(eol);
            }
            out.splice(at..at, added);
        }
        None => {
            if let Some(last) = out.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(eol);
            }
            out.push(format!("[{section}]{eol}"));
            out.extend(added);
        }
    }
    out.concat()
}

/// The codes of a fragment, as (section, name, lines of the code including its `$Name` line).
fn codes(fragment: &str) -> Vec<(&'static str, String, Vec<String>)> {
    let mut found: Vec<(&'static str, String, Vec<String>)> = Vec::new();
    for line in lines(fragment) {
        if is_header(line.text) {
            continue;
        }
        let Some((section, _)) = SECTIONS.iter().find(|(s, _)| Some(*s) == line.section) else {
            continue;
        };
        if let Some(name) = line.text.strip_prefix('$') {
            found.push((section, name.to_owned(), vec![line.text.to_owned()]));
        } else if let Some((s, _, body)) = found.last_mut()
            && s == section
            && !line.text.trim().is_empty()
        {
            body.push(line.text.to_owned());
        }
    }
    found
}

/// `text` with every code of `fragment` it does not have by name.
pub(super) fn place(text: &str, fragment: &str) -> String {
    let mut text = text.to_owned();
    for (section, name, body) in codes(fragment) {
        if !names(&text, section).contains(&name.as_str()) {
            text = append(&text, section, &body);
        }
    }
    text
}

/// `text` with `$name` under `enabled`, unless it is there.
pub(super) fn enable(text: &str, enabled: &str, name: &str) -> String {
    if names(text, enabled).contains(&name) {
        return text.to_owned();
    }
    append(text, enabled, &[format!("${name}")])
}

#[cfg(test)]
mod tests;
