//! An XML file as an index of its elements and attributes, each with the byte span it occupies.
//! Text between elements, comments, processing instructions and the declaration are skipped, not
//! kept, which is why they survive an edit untouched.

use crate::adapters::codec::error::CodecError;
use crate::adapters::codec::text::{bom_len, line_of};

#[derive(Debug)]
pub(super) struct Element {
    pub(super) name: String,
    /// The `<` of the opening tag.
    pub(super) start: usize,
    /// Where the opening tag's name ends, which is where a new attribute goes if it has none.
    pub(super) name_end: usize,
    pub(super) attrs: Vec<Attr>,
    /// Just after the opening tag's `>`.
    pub(super) open_end: usize,
    pub(super) self_closing: bool,
    pub(super) children: Vec<Element>,
    /// The `<` of the closing tag; for a self-closing element, the same as `open_end`.
    pub(super) close_start: usize,
    /// Just after the closing tag's `>`.
    pub(super) end: usize,
}

#[derive(Debug)]
pub(super) struct Attr {
    pub(super) name: String,
    /// Where the whitespace before the attribute begins.
    pub(super) gap_start: usize,
    /// Just after the closing quote.
    pub(super) end: usize,
    /// The text between the quotes.
    pub(super) value_start: usize,
    pub(super) value_end: usize,
    pub(super) quote: char,
    /// The value with entities resolved.
    pub(super) value: String,
}

impl Element {
    pub(super) fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name == name)
    }
}

pub(super) fn parse(file: &str, text: &str) -> Result<Vec<Element>, CodecError> {
    let bytes = text.as_bytes();
    let err = |at: usize, message: &str| CodecError::at(file, line_of(text, at), message);
    let mut pos = bom_len(text);
    let mut stack: Vec<Element> = Vec::new();
    let mut roots: Vec<Element> = Vec::new();

    while pos < bytes.len() {
        let Some(lt) = text[pos..].find('<').map(|n| pos + n) else {
            break;
        };
        pos = lt;
        let rest = &text[pos..];
        if rest.starts_with("<!--") {
            pos = skip_past(text, pos, "-->").ok_or_else(|| err(pos, "comment is never closed"))?;
        } else if rest.starts_with("<![CDATA[") {
            pos = skip_past(text, pos, "]]>")
                .ok_or_else(|| err(pos, "CDATA section is never closed"))?;
        } else if rest.starts_with("<?") {
            pos = skip_past(text, pos, "?>")
                .ok_or_else(|| err(pos, "processing instruction is never closed"))?;
        } else if rest.starts_with("<!") {
            pos = skip_declaration(text, pos)
                .ok_or_else(|| err(pos, "declaration is never closed"))?;
        } else if let Some(close) = rest.strip_prefix("</") {
            let gt = close
                .find('>')
                .ok_or_else(|| err(pos, "closing tag is never finished"))?;
            let name = close[..gt].trim();
            let end = pos + 2 + gt + 1;
            let Some(mut element) = stack.pop() else {
                return Err(err(pos, &format!("`</{name}>` closes nothing")));
            };
            if element.name != name {
                return Err(err(
                    pos,
                    &format!(
                        "`</{name}>` does not match the `<{}>` opened on line {}",
                        element.name,
                        line_of(text, element.start)
                    ),
                ));
            }
            element.close_start = pos;
            element.end = end;
            attach(&mut stack, &mut roots, element);
            pos = end;
        } else {
            let (element, next) = open_tag(file, text, pos)?;
            if element.self_closing {
                attach(&mut stack, &mut roots, element);
            } else {
                stack.push(element);
            }
            pos = next;
        }
    }
    if let Some(open) = stack.last() {
        return Err(err(
            open.start,
            &format!("`<{}>` is never closed", open.name),
        ));
    }
    Ok(roots)
}

fn attach(stack: &mut [Element], roots: &mut Vec<Element>, element: Element) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(element),
        None => roots.push(element),
    }
}

fn skip_past(text: &str, from: usize, end: &str) -> Option<usize> {
    text[from..].find(end).map(|n| from + n + end.len())
}

/// `<!DOCTYPE ...>`, whose `[ ... ]` subset may hold `>`.
fn skip_declaration(text: &str, from: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in text[from..].char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '>' if depth == 0 => return Some(from + at + 1),
            _ => {}
        }
    }
    None
}

fn open_tag(file: &str, text: &str, start: usize) -> Result<(Element, usize), CodecError> {
    let err = |at: usize, message: &str| CodecError::at(file, line_of(text, at), message);
    let bytes = text.as_bytes();
    let mut pos = start + 1;
    while pos < bytes.len() && !matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>') {
        pos += 1;
    }
    let name = &text[start + 1..pos];
    if name.is_empty() {
        return Err(err(start, "`<` is not followed by an element name"));
    }
    let name_end = pos;
    let mut attrs = Vec::new();
    loop {
        let gap_start = pos;
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n') {
            pos += 1;
        }
        match bytes.get(pos) {
            None => return Err(err(start, &format!("`<{name}` is never finished"))),
            Some(b'>') => {
                return Ok((
                    element(name, start, name_end, attrs, pos + 1, false),
                    pos + 1,
                ));
            }
            Some(b'/') if bytes.get(pos + 1) == Some(&b'>') => {
                return Ok((
                    element(name, start, name_end, attrs, pos + 2, true),
                    pos + 2,
                ));
            }
            Some(_) => {}
        }
        let name_start = pos;
        while pos < bytes.len()
            && !matches!(
                bytes[pos],
                b'=' | b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/'
            )
        {
            pos += 1;
        }
        let attr_name = &text[name_start..pos];
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n') {
            pos += 1;
        }
        if bytes.get(pos) != Some(&b'=') || attr_name.is_empty() {
            return Err(err(name_start, "an attribute needs `=` and a quoted value"));
        }
        pos += 1;
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n') {
            pos += 1;
        }
        let quote = match bytes.get(pos) {
            Some(q @ (b'"' | b'\'')) => *q as char,
            _ => {
                return Err(err(
                    pos.min(bytes.len().saturating_sub(1)),
                    "an attribute value must be quoted",
                ));
            }
        };
        let value_start = pos + 1;
        let Some(len) = text[value_start..].find(quote) else {
            return Err(err(pos, "attribute value is never closed"));
        };
        let value_end = value_start + len;
        pos = value_end + 1;
        attrs.push(Attr {
            name: attr_name.to_owned(),
            gap_start,
            end: pos,
            value_start,
            value_end,
            quote,
            value: unescape(&text[value_start..value_end]),
        });
    }
}

fn element(
    name: &str,
    start: usize,
    name_end: usize,
    attrs: Vec<Attr>,
    open_end: usize,
    self_closing: bool,
) -> Element {
    Element {
        name: name.to_owned(),
        start,
        name_end,
        attrs,
        open_end,
        self_closing,
        children: Vec::new(),
        close_start: open_end,
        end: open_end,
    }
}

/// Resolves `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and numeric references; anything else
/// is left as written.
pub(super) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest.find(';') else { break };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_cover_tags_attributes_and_content() {
        let text = "<?xml version=\"1.0\"?>\n<a x=\"1\"  y='2'>\n  <b>t&amp;u</b>\n  <c/>\n</a>\n";
        let roots = parse("f.xml", text).unwrap();
        let a = &roots[0];
        assert_eq!(
            &text[a.start..a.end],
            "<a x=\"1\"  y='2'>\n  <b>t&amp;u</b>\n  <c/>\n</a>"
        );
        assert_eq!(&text[a.attrs[1].gap_start..a.attrs[1].end], "  y='2'");
        assert_eq!(&text[a.attrs[0].value_start..a.attrs[0].value_end], "1");
        let b = &a.children[0];
        assert_eq!(&text[b.open_end..b.close_start], "t&amp;u");
        assert!(a.children[1].self_closing);
    }

    #[test]
    fn several_roots_and_markup_to_skip_are_fine() {
        let text =
            "<!DOCTYPE x [<!ENTITY a \"b\">]>\n<!-- c <d> -->\n<a/>\n<b><![CDATA[<x>]]></b>\n";
        assert_eq!(parse("f.xml", text).unwrap().len(), 2);
    }

    #[test]
    fn entities_are_resolved() {
        assert_eq!(unescape("a&amp;b&lt;&#65;&#x42;&bogus;"), "a&b<AB&bogus;");
    }

    #[test]
    fn a_broken_file_is_refused_with_the_line() {
        for (text, line) in [
            ("<a>\n<b>\n</a>\n", 3),
            ("<a>\n</a>\n</b>", 3),
            ("<a>\n<b x=1/>\n</a>", 2),
            ("<a>\n<b>", 2),
            ("<a x=\"1>", 1),
        ] {
            let err = parse("f.xml", text).unwrap_err();
            assert_eq!(err.line, Some(line), "{text:?}: {err}");
        }
    }
}
