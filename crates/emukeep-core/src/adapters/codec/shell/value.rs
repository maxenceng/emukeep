//! How a shell word stands for text, and how text is written as one.

use crate::intent::Value;

use super::super::scalar;

/// How the value of an assignment is quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quote {
    Bare,
    Double,
    Single,
}

/// The text the word `raw` stands for. Nothing is expanded: a `$` is read as written.
pub(super) fn decode(raw: &str, quote: Quote) -> String {
    match quote {
        Quote::Single => raw[1..raw.len() - 1].to_owned(),
        Quote::Double => unescape(&raw[1..raw.len() - 1], &['\\', '"', '$', '`']),
        Quote::Bare => unescape(raw, &[]),
    }
}

/// Whether the shell expands the word `raw` when it sources the file: an unescaped `$` or backtick
/// outside single quotes, or a `~` that starts a bare word or follows a `:` in it. What such a word
/// holds depends on the shell that reads it, so emukeep neither reads nor rewrites it.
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

/// `text` with each backslash that escapes a character dropped. In double quotes a backslash only
/// escapes `special`; in a bare word (`special` empty) it escapes any character.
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

/// `value` as a word a shell reads back as the same text. `quote` is how the word it replaces was
/// quoted: a quoted word stays quoted, and a bare one is quoted only when the text needs it.
/// `None` for text a single-line word cannot hold.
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
