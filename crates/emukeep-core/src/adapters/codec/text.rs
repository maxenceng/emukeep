//! Byte-offset helpers every codec shares. Offsets always sit on char boundaries because they
//! come from scanning for ASCII delimiters.

use std::ops::Range;

/// Length of a leading UTF-8 byte order mark, which no codec reads as content and none removes.
pub(super) fn bom_len(text: &str) -> usize {
    if text.starts_with('\u{feff}') { 3 } else { 0 }
}

/// The line terminator the file uses: its first one, `\n` when it has none.
pub(super) fn eol_of(text: &str) -> &'static str {
    match text.find('\n') {
        Some(at) if text[..at].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// The 1-based line holding `offset`.
pub(super) fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

/// Where the line holding `offset` starts: after the byte order mark on the first line, so that
/// removing or inserting a whole line never touches it.
pub(super) fn line_start(text: &str, offset: usize) -> usize {
    text[..offset]
        .rfind('\n')
        .map_or_else(|| bom_len(text), |at| at + 1)
}

/// Where the line holding `offset` ends, after its terminator.
pub(super) fn line_next(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map_or(text.len(), |at| offset + at + 1)
}

/// The text before `offset`'s line terminator: `offset` moved back over `\r`.
pub(super) fn trim_cr(text: &str, end: usize) -> usize {
    if text[..end].ends_with('\r') {
        end - 1
    } else {
        end
    }
}

/// Replaces `range` of `text` with `with`; the only way a codec changes a file.
pub(super) fn splice(text: &mut String, range: Range<usize>, with: &str) {
    text.replace_range(range, with);
}

/// True when only spaces and tabs sit between the line start and `offset`.
pub(super) fn only_blank_before(text: &str, offset: usize) -> bool {
    text[line_start(text, offset)..offset]
        .bytes()
        .all(|b| b == b' ' || b == b'\t')
}

/// The leading spaces and tabs of the line holding `offset`.
pub(super) fn indent_of(text: &str, offset: usize) -> &str {
    let start = line_start(text, offset);
    let rest = &text[start..];
    let len = rest
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    &rest[..len]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eol_is_the_first_terminator_seen() {
        assert_eq!(eol_of("a\r\nb\n"), "\r\n");
        assert_eq!(eol_of("a\nb\r\n"), "\n");
        assert_eq!(eol_of("no newline"), "\n");
    }

    #[test]
    fn lines_count_from_one() {
        assert_eq!(line_of("a\nb\nc", 0), 1);
        assert_eq!(line_of("a\nb\nc", 2), 2);
        assert_eq!(line_of("a\nb\nc", 4), 3);
    }

    #[test]
    fn a_bom_is_three_bytes() {
        assert_eq!(bom_len("\u{feff}x"), 3);
        assert_eq!(bom_len("x"), 0);
    }
}
