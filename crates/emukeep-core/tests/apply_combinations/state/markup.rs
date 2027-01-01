//! XML and YAML documents as paths and what they hold, enough for the files emulators write.

use std::collections::BTreeMap;

/// `a/b[1]` for the text of the second `b` of `a`, `a/b[1]/` for the element itself and
/// `a/b[1]/@c` for its attribute `c`.
pub(super) fn xml(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open: Vec<(String, BTreeMap<String, usize>)> = vec![(String::new(), BTreeMap::new())];
    let mut rest = text;
    while let Some(from) = rest.find('<') {
        let between = rest[..from].trim();
        if !between.is_empty() {
            found.push((open.last().expect("a root").0.clone(), between.to_owned()));
        }
        if let Some(comment) = rest[from..].strip_prefix("<!--") {
            let (comment, after) = comment.split_once("-->").expect("a closed comment");
            let parent = &open.last().expect("a root").0;
            found.push((format!("{parent}/#"), comment.trim().to_owned()));
            rest = after;
            continue;
        }
        let to = from + rest[from..].find('>').expect("a closed tag");
        let tag = &rest[from + 1..to];
        rest = &rest[to + 1..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if tag.starts_with('/') {
            open.pop();
            continue;
        }
        let closed = tag.ends_with('/');
        let tag = tag.trim_end_matches('/').trim();
        let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let (parent, children) = open.last_mut().expect("a parent");
        let index = children.entry(name.to_owned()).or_default();
        let path = format!("{parent}/{name}[{index}]");
        *index += 1;
        found.push((format!("{path}/"), String::new()));
        assert!(!attributes.contains("='"), "an attribute in single quotes");
        let mut quoted = attributes.split('"');
        while let (Some(name), Some(value)) = (quoted.next(), quoted.next()) {
            let name = name.trim().trim_end_matches('=').trim_end();
            found.push((format!("{path}/@{name}"), value.to_owned()));
        }
        if !closed {
            open.push((path, BTreeMap::new()));
        }
    }
    if !rest.trim().is_empty() {
        found.push((String::from("/"), rest.trim().to_owned()));
    }
    found
}

/// `a/b` for the value of `b` in the map `a`.
pub(super) fn yaml(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open: Vec<(usize, String)> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let indent = line.len() - line.trim_start().len();
        let line = line.trim();
        while open.last().is_some_and(|(at, _)| *at >= indent) {
            open.pop();
        }
        let path: String = open.iter().map(|(_, name)| format!("{name}/")).collect();
        match line
            .split_once(": ")
            .or_else(|| line.strip_suffix(':').map(|name| (name, "")))
        {
            Some((name, value)) if !line.starts_with(['#', '-']) => {
                found.push((format!("{path}{name}"), value.to_owned()));
                open.push((indent, name.to_owned()));
            }
            _ => found.push((format!("{path}-"), line.to_owned())),
        }
    }
    found
}
