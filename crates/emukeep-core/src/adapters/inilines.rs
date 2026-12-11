//! Editing the lines of an INI file as text, for what the INI codec does not edit: lines that
//! are not `key = value` (Dolphin's codes) and keys that repeat (PCSX2's `Enable` lists). The
//! file is opened again with the codec after. Nothing here changes a line it does not name, nor
//! the file's line endings.

pub(super) fn is_header(line: &str) -> bool {
    line.trim().starts_with('[') && line.trim().ends_with(']')
}

/// `text` with `new` lines at the end of `section`, after its last line that is not blank. The
/// section is added at the end of the file when it is not there.
pub(super) fn append(text: &str, section: &str, new: &[String]) -> String {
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

/// `text` without the lines of `section` for which `drop` holds (given the line without its line
/// break); the section's header stays.
pub(super) fn remove_lines(text: &str, section: &str, drop: impl Fn(&str) -> bool) -> String {
    let mut current = None;
    text.split_inclusive('\n')
        .filter(|line| {
            let body = line.trim_end_matches(['\r', '\n']);
            if is_header(body) {
                current = Some(body.trim().to_owned());
                return true;
            }
            current.as_deref() != Some(&format!("[{section}]")) || !drop(body)
        })
        .collect()
}

#[cfg(test)]
mod tests;
