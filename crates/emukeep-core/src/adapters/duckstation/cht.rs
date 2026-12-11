//! `.cht` files, as DuckStation reads them (`Cheats::ParseFile` and `FindChtFilesOnDisk`): which
//! files are a game's, and which codes in them a name in `Enable` turns on.
//!
//! A file is a list of codes, each a `[Name]` line, lines of settings (`Key = value`) and the
//! lines of the code itself. A code with no code lines is dropped, and so is one that says
//! `Ignore = true`. A code that is `Activation = Manual` is started by the player and is not
//! turned on by `Enable`. A later code of the same name replaces the earlier. What is not checked
//! here is whether the lines of a code are ones DuckStation can parse: it drops a code that is
//! not, and an `Enable` for it then does nothing.

use super::ini;

/// Whether DuckStation reads the file called `file_name` for the game with `serial`: any file
/// called `<serial>*.cht` (`GetChtTemplate`, `FindChtFilesOnDisk`). The name is compared as it is
/// written: on Linux a wildcard match is case sensitive. A file that holds the game's hash in its
/// name is only read for a disc with that hash, which is not known here, so every one counts.
pub(super) fn is_for_game(file_name: &str, serial: &str) -> bool {
    file_name.len() >= serial.len() + ".cht".len()
        && file_name.starts_with(serial)
        && file_name.ends_with(".cht")
}

/// The names `Enable` can turn on among the codes of `text`, in order, each once.
pub(super) fn names(text: &str) -> Vec<String> {
    let mut codes: Vec<(String, bool)> = Vec::new();
    let mut state = Code::default();
    let mut group = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("#group=") {
            name.trim().clone_into(&mut group);
            continue;
        }
        if line.starts_with("#type=") {
            continue;
        }
        if let Some(name) = line.strip_prefix("#activation=") {
            state.manual = manual(name.trim()).unwrap_or(state.manual);
            continue;
        }
        if line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            // A line that is not `[name]` with something in it is not a code's name.
            let Some(name) = rest.strip_suffix(']').map(str::trim) else {
                continue;
            };
            if line.len() < 3 || name.is_empty() {
                continue;
            }
            if !state.name.is_empty() {
                state.finish(&mut codes, &mut group);
            }
            state.name = if group.is_empty() {
                name.to_owned()
            } else {
                format!("{group}\\{name}")
            };
            continue;
        }
        let line = strip_comment(line);
        if line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match (key.trim(), value.trim()) {
                ("Activation", value) => state.manual = manual(value).unwrap_or(state.manual),
                ("Ignore", value) => state.ignored = ini::is_true(value),
                _ => {}
            }
            continue;
        }
        state.has_body = true;
    }
    state.finish(&mut codes, &mut group);
    codes
        .into_iter()
        .filter_map(|(name, manual)| (!manual).then_some(name))
        .collect()
}

/// The code being read.
#[derive(Default)]
struct Code {
    name: String,
    manual: bool,
    ignored: bool,
    has_body: bool,
}

impl Code {
    /// Ends the code: it is kept unless it has no lines of code or is ignored. A group named
    /// before it is used up with it.
    fn finish(&mut self, codes: &mut Vec<(String, bool)>, group: &mut String) {
        if !self.has_body {
            self.name.clear();
            self.manual = false;
            return;
        }
        let name = std::mem::take(&mut self.name);
        let manual = std::mem::take(&mut self.manual);
        self.has_body = false;
        group.clear();
        if std::mem::take(&mut self.ignored) {
            return;
        }
        match codes.iter_mut().find(|(known, _)| *known == name) {
            Some(known) => known.1 = manual,
            None => codes.push((name, manual)),
        }
    }
}

/// Whether an activation called `name` is the player's: `None` for a name DuckStation does not
/// know, which leaves the activation as it was.
fn manual(name: &str) -> Option<bool> {
    match name {
        "Manual" => Some(true),
        "EndFrame" | "StartFrame" => Some(false),
        _ => None,
    }
}

/// `line` up to the first `#` or `;` that a backslash does not escape (`StripComment`).
fn strip_comment(line: &str) -> &str {
    let mut from = 0;
    while let Some(at) = line[from..].find(['#', ';']).map(|at| at + from) {
        if at > 0 && line.as_bytes()[at - 1] == b'\\' {
            from = at + 1;
        } else {
            return line[..at].trim();
        }
    }
    line.trim()
}

#[cfg(test)]
mod tests;
