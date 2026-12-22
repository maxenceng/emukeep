//! The `key = value` lines of an INI-like file, with where each value is in the bytes.
//!
//! Read the way the emulators' own readers do it: a line is a header between `[` and `]`, a
//! comment when it starts with `#` or `;`, and otherwise a key and a value around the first `=`,
//! each without the space around it. Names are kept as written; comparing them is the caller's,
//! as a reader that ignores case does.

use std::ops::Range;

/// One `key = value` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    /// The section it is under, as written between the brackets; empty before any.
    pub section: String,
    pub key: String,
    /// The value's bytes, without the space around them; quotes, when there are, included.
    pub value: Range<usize>,
}

/// Every `key = value` line of `bytes`, in order.
pub(crate) fn lines(bytes: &[u8]) -> Vec<Line> {
    let mut found = Vec::new();
    let mut section = String::new();
    let mut start = 0;
    while start < bytes.len() {
        let end = bytes[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |at| start + at);
        let line = &bytes[start..end];
        let body = trim(line);
        let at = |range: Range<usize>| start + range.start..start + range.end;
        if body.is_empty() || matches!(line_first(body), b'#' | b';') {
            // Nothing to read.
        } else if line_first(body) == b'[' {
            if let Some(close) = body.iter().position(|&b| b == b']') {
                section = String::from_utf8_lossy(&body[1..close]).into_owned();
            }
        } else if let Some(equals) = line.iter().position(|&b| b == b'=') {
            let key = trim(&line[..equals]);
            let value = trim_range(line, equals + 1..line.len());
            found.push(Line {
                section: section.clone(),
                key: String::from_utf8_lossy(key).into_owned(),
                value: at(value),
            });
        }
        start = end + 1;
    }
    found
}

fn line_first(body: &[u8]) -> u8 {
    body.first().copied().unwrap_or(0)
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r')
}

fn trim(bytes: &[u8]) -> &[u8] {
    let range = trim_range(bytes, 0..bytes.len());
    &bytes[range]
}

fn trim_range(bytes: &[u8], range: Range<usize>) -> Range<usize> {
    let mut start = range.start;
    let mut end = range.end;
    while start < end && is_space(bytes[start]) {
        start += 1;
    }
    while end > start && is_space(bytes[end - 1]) {
        end -= 1;
    }
    start..end
}

/// `range` without a double quote at each end, when it has both.
pub(crate) fn unquoted(bytes: &[u8], range: Range<usize>) -> Range<usize> {
    if range.len() >= 2 && bytes[range.start] == b'"' && bytes[range.end - 1] == b'"' {
        range.start + 1..range.end - 1
    } else {
        range
    }
}
