fn trimmed(line: &str) -> &str {
    let line = line.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\u{b}');
    match line.find("//") {
        Some(at) => &line[..at],
        None => line,
    }
}

fn header(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    (line.len() > 2).then_some(inner)
}

fn is_key(line: &str, key: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(found, _)| found.trim_matches(|c: char| c.is_ascii_whitespace()) == key)
}

pub(super) fn names(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(name) = header(trimmed(line))
            && !found.iter().any(|known| known == name)
        {
            found.push(name.to_owned());
        }
    }
    found
}

pub(super) fn has_unlabelled_patch(text: &str) -> bool {
    for line in text.lines() {
        let line = trimmed(line);
        if line.is_empty() {
            continue;
        }
        if header(line).is_some() {
            return false;
        }
        if is_key(line, "patch") {
            return true;
        }
    }
    false
}

pub(super) fn is_for_game(file_name: &str, serial: &str, crc: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".pnach") else {
        return false;
    };
    let with_serial = format!(
        "{}_{}",
        serial.to_ascii_lowercase(),
        crc.to_ascii_lowercase()
    );
    stem.starts_with(&with_serial) || stem.starts_with(&crc.to_ascii_lowercase())
}

#[cfg(test)]
mod tests;
