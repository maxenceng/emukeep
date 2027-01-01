//! A JSON document as `path/to/key` and the literal it holds.

pub(super) fn keys(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text.trim_start_matches('\u{feff}');
    value(&mut rest, "", &mut found);
    assert!(rest.trim().is_empty(), "the JSON goes on after its end");
    found
}

fn value(rest: &mut &str, path: &str, found: &mut Vec<(String, String)>) {
    *rest = rest.trim_start();
    let close = match rest.chars().next() {
        Some('{') => '}',
        Some('[') => ']',
        Some('"') => {
            let text = string(rest);
            found.push((path.to_owned(), format!("\"{text}\"")));
            return;
        }
        _ => {
            let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
            found.push((path.to_owned(), rest[..end].trim().to_owned()));
            *rest = &rest[end..];
            return;
        }
    };
    *rest = &rest[1..];
    let mut index = 0;
    loop {
        *rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix(close) {
            *rest = after;
            break;
        }
        if index > 0 {
            let next = rest.strip_prefix(',').map(str::trim_start);
            *rest = next.unwrap_or_else(|| panic!("the JSON at {path} lacks a `,`"));
            assert!(!rest.starts_with(close), "the JSON at {path} ends on a `,`");
        }
        assert!(!rest.is_empty(), "the JSON at {path} is not closed");
        let name = if close == '}' {
            let name = string(rest);
            *rest = rest.trim_start().strip_prefix(':').expect("a `:`");
            name
        } else {
            index.to_string()
        };
        index += 1;
        value(rest, &format!("{path}/{name}"), found);
    }
    if index == 0 {
        found.push((path.to_owned(), format!("empty {close}")));
    }
}

/// The string `rest` starts with, as written between its quotes.
fn string(rest: &mut &str) -> String {
    let body = &rest[1..];
    let mut escaped = false;
    for (at, c) in body.char_indices() {
        if c == '"' && !escaped {
            *rest = &body[at + 1..];
            return body[..at].to_owned();
        }
        escaped = c == '\\' && !escaped;
    }
    panic!("a JSON string is not closed");
}
