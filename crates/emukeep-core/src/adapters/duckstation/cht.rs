use super::ini;

pub(super) fn is_for_game(file_name: &str, serial: &str) -> bool {
    file_name.len() >= serial.len() + ".cht".len()
        && file_name.starts_with(serial)
        && file_name.ends_with(".cht")
}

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

#[derive(Default)]
struct Code {
    name: String,
    manual: bool,
    ignored: bool,
    has_body: bool,
}

impl Code {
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

fn manual(name: &str) -> Option<bool> {
    match name {
        "Manual" => Some(true),
        "EndFrame" | "StartFrame" => Some(false),
        _ => None,
    }
}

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
