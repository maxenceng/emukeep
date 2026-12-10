//! The text an edit splices in or cuts out, laid out like the members around it.

use crate::adapters::codec::text::{eol_of, indent_of, line_next, line_start, only_blank_before};
use std::ops::Range;

use super::tree::{Container, Member};

/// How the members of one container are written, copied for a new one.
pub(super) struct Layout {
    pub(super) multiline: bool,
    /// The indentation of a member (multi-line) or the text before it (single-line).
    pub(super) indent: String,
    /// The text between a key and its value: `: ` or `:`.
    pub(super) separator: String,
    /// The text after a comma, on a single line.
    pub(super) gap: String,
    pub(super) eol: &'static str,
    pub(super) unit: String,
}

impl Layout {
    pub(super) fn of(text: &str, container: &Container) -> Self {
        let eol = eol_of(text);
        let unit = indent_unit(text);
        let sibling = container.members.last();
        let separator = sibling
            .filter(|m| m.name.is_some())
            .map(|m| {
                let key_end = text[m.start + 1..m.value.start]
                    .rfind('"')
                    .map_or(m.start, |at| m.start + 1 + at + 1);
                text[key_end..m.value.start].to_owned()
            })
            .or_else(|| document_separator(text))
            .unwrap_or_else(|| ": ".to_owned());
        match sibling {
            Some(last) => {
                let before = container
                    .members
                    .iter()
                    .rev()
                    .nth(1)
                    .map_or(container.open + 1, |prev| {
                        prev.comma.unwrap_or(prev.value.end)
                    });
                let multiline = text[before..last.start].contains('\n');
                let gap = container
                    .members
                    .iter()
                    .rev()
                    .nth(1)
                    .and_then(|prev| prev.comma)
                    .map_or(" ".to_owned(), |comma| {
                        text[comma + 1..last.start].to_owned()
                    });
                Self {
                    multiline,
                    indent: if multiline {
                        indent_of(text, last.start).to_owned()
                    } else {
                        String::new()
                    },
                    separator,
                    gap: if multiline { String::new() } else { gap },
                    eol,
                    unit,
                }
            }
            None => {
                let base = indent_of(text, container.open);
                Self {
                    multiline: text.contains('\n'),
                    indent: format!("{base}{unit}"),
                    separator,
                    gap: " ".to_owned(),
                    eol,
                    unit,
                }
            }
        }
    }

    /// `"name": value` or just `value` for an array item.
    pub(super) fn member(&self, name: Option<&str>, value: &str) -> String {
        match name {
            Some(name) => format!("{}{}{value}", quote(name), self.separator),
            None => value.to_owned(),
        }
    }

    /// An object holding `path` nested, innermost key last, at member indentation `indent`.
    pub(super) fn nested(&self, path: &[String], leaf: (&str, &str), indent: &str) -> String {
        let Some((first, rest)) = path.split_first() else {
            return self.object_of(&self.member(Some(leaf.0), leaf.1), indent);
        };
        let inner = format!("{indent}{}", self.unit);
        let value = self.nested(rest, leaf, &inner);
        self.object_of(&self.member(Some(first), &value), indent)
    }

    fn object_of(&self, member: &str, indent: &str) -> String {
        if self.multiline {
            let inner = format!("{indent}{}", self.unit);
            format!("{{{eol}{inner}{member}{eol}{indent}}}", eol = self.eol)
        } else {
            format!("{{{member}}}")
        }
    }
}

/// A JSON string literal.
pub(super) fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The indentation step of the file: the first indented line's own indentation.
fn indent_unit(text: &str) -> String {
    text.lines()
        .find(|l| l.starts_with([' ', '\t']) && !l.trim().is_empty())
        .map_or_else(
            || "  ".to_owned(),
            |l| l[..l.len() - l.trim_start_matches([' ', '\t']).len()].to_owned(),
        )
}

fn document_separator(text: &str) -> Option<String> {
    let colon = text.find("\":")?;
    let after = &text[colon + 2..];
    let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
    Some(format!(":{}", &after[..spaces]))
}

/// Where a new member goes and what to write there, for a container that has members.
pub(super) fn append(
    text: &str,
    container: &Container,
    layout: &Layout,
    member: &str,
) -> (Range<usize>, String) {
    let Some(last) = container.members.last() else {
        return empty_container(text, container, layout, member);
    };
    let trailing = last.comma;
    let end = trailing.map_or(last.value.end, |comma| comma + 1);
    let comma_after = if trailing.is_some() { "," } else { "" };
    let comma_before = if trailing.is_some() { "" } else { "," };
    let body = if layout.multiline {
        format!(
            "{comma_before}{}{}{member}{comma_after}",
            layout.eol, layout.indent
        )
    } else {
        format!("{comma_before}{}{member}{comma_after}", layout.gap)
    };
    (end..end, body)
}

fn empty_container(
    text: &str,
    container: &Container,
    layout: &Layout,
    member: &str,
) -> (Range<usize>, String) {
    let base = indent_of(text, container.open);
    let body = if layout.multiline {
        format!(
            "{eol}{}{member}{eol}{base}",
            layout.indent,
            eol = layout.eol
        )
    } else {
        member.to_owned()
    };
    // Whatever sits between the brackets of an empty container is replaced.
    (container.open + 1..container.close, body)
}

/// The byte range that removes member `ix` of `container` and nothing else of the file.
pub(super) fn removal(text: &str, container: &Container, ix: usize) -> Range<usize> {
    let member = &container.members[ix];
    let end = member.value.end;
    let own_line = only_blank_before(text, member.start)
        && text[member_end(member)..line_next(text, member_end(member))]
            .trim()
            .is_empty();
    match member.comma {
        Some(comma) => {
            if own_line {
                line_start(text, member.start)..line_next(text, comma + 1)
            } else {
                let after = text[comma + 1..].len()
                    - text[comma + 1..].trim_start_matches([' ', '\t']).len();
                member.start..comma + 1 + after
            }
        }
        None if ix > 0 => {
            let before = container.members[ix - 1].comma.unwrap_or(end);
            before..end
        }
        None if own_line => line_start(text, member.start)..line_next(text, end),
        None => container.open + 1..container.close,
    }
}

fn member_end(member: &Member) -> usize {
    member.comma.map_or(member.value.end, |c| c + 1)
}
