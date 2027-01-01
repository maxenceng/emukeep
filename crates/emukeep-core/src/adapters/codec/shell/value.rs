use crate::intent::Value;

use super::super::scalar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quote {
    Bare,
    Double,
    Single,
}

pub(super) fn decode(raw: &str, quote: Quote) -> String {
    match quote {
        Quote::Single => raw[1..raw.len() - 1].to_owned(),
        Quote::Double => unescape(&raw[1..raw.len() - 1], &['\\', '"', '$', '`']),
        Quote::Bare => unescape(raw, &[]),
    }
}

pub(super) fn expands(raw: &str, quote: Quote) -> bool {
    let inner = match quote {
        Quote::Single => return false,
        Quote::Double => &raw[1..raw.len() - 1],
        Quote::Bare => raw,
    };
    let mut previous = None;
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
                previous = None;
                continue;
            }
            '$' | '`' => return true,
            '~' if quote == Quote::Bare && matches!(previous, None | Some(':')) => return true,
            _ => {}
        }
        previous = Some(c);
    }
    false
}

fn unescape(text: &str, special: &[char]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&next) if c == '\\' && (special.is_empty() || special.contains(&next)) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

pub(super) fn encode(value: &Value, quote: Quote) -> Option<String> {
    let text = scalar::render(value);
    if text.contains(['\n', '\r']) {
        return None;
    }
    let bare = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./:@%+=,-".contains(c));
    Some(match quote {
        Quote::Single if !text.contains('\'') => format!("'{text}'"),
        Quote::Bare if bare => text,
        _ if matches!(value, Value::String(_)) || !bare => double(&text),
        Quote::Double => double(&text),
        _ => text,
    })
}

fn double(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        if matches!(c, '\\' | '"' | '$' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}
