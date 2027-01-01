pub(super) fn is_header(line: &str) -> bool {
    line.trim().starts_with('[') && line.trim().ends_with(']')
}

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
