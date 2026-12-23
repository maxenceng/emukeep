//! The TOML codec, on `toml_edit`'s parser, which reports a byte span for every key and value.
//! Edits splice those spans like every other codec; the document is never re-serialised.
//!
//! Not supported, and refused with the line rather than guessed at: adding or removing keys
//! inside inline tables, arrays and dotted-key tables (replacing a plain value there works),
//! removing a table, and adding a section below an array-of-tables item. A key written twice is
//! not valid TOML, so such a file fails to parse and is refused there.

mod walk;

use std::ops::Range;

use toml_edit::{Document, Table, Value as TValue};

use crate::intent::{NativeKey, Value};

use super::error::CodecError;
use super::path;
use super::text::{bom_len, eol_of, indent_of, line_next, line_of, line_start, splice};
use super::{Codec, scalar};
use walk::{Node, Walk};

pub(super) struct TomlFile {
    file: String,
    text: String,
    doc: Document<String>,
}

fn parse(file: &str, text: &str) -> Result<Document<String>, CodecError> {
    Document::parse(text.to_owned()).map_err(|e| {
        let line = e.span().map_or(1, |s| line_of(text, s.start));
        CodecError::at(file, line, e.message().to_owned())
    })
}

impl TomlFile {
    pub(super) fn open(file: &str, text: &str) -> Result<Self, CodecError> {
        Ok(Self {
            file: file.to_owned(),
            text: text.to_owned(),
            doc: parse(file, text)?,
        })
    }

    fn reparse(&mut self) -> Result<(), CodecError> {
        self.doc = parse(&self.file, &self.text)?;
        Ok(())
    }

    fn line(&self, span: Option<Range<usize>>) -> usize {
        span.map_or(1, |s| line_of(&self.text, s.start))
    }

    fn refuse(&self, span: Option<Range<usize>>, message: impl Into<String>) -> CodecError {
        CodecError::at(&self.file, self.line(span), message)
    }

    fn walk<'a>(&'a self, segments: &'a [String]) -> Result<Walk<'a>, CodecError> {
        walk::walk(self.doc.as_item(), segments).map_err(|e| self.refuse(e.span, e.message))
    }

    fn read(&self, node: &Node<'_>, key: &str) -> Result<Option<Value>, CodecError> {
        let Node::Scalar(v) = node else {
            return Err(self.refuse(
                node.span(),
                format!("`{key}` holds {}, not a plain value", node.describe()),
            ));
        };
        Ok(Some(match v {
            TValue::String(s) => Value::String(s.value().clone()),
            TValue::Integer(i) => Value::Integer(*i.value()),
            TValue::Float(f) => Value::Float(*f.value()),
            TValue::Boolean(b) => Value::Boolean(*b.value()),
            other => Value::String(
                other
                    .span()
                    .map_or_else(String::new, |s| self.text[s].to_owned()),
            ),
        }))
    }

    fn holds(node: &Node<'_>, value: &Value) -> bool {
        match (node, value) {
            (Node::Scalar(TValue::String(s)), Value::String(v)) => s.value() == v,
            (Node::Scalar(TValue::Integer(i)), Value::Integer(v)) => i.value() == v,
            (Node::Scalar(TValue::Float(f)), Value::Float(v)) => f.value() == v,
            (Node::Scalar(TValue::Boolean(b)), Value::Boolean(v)) => b.value() == v,
            _ => false,
        }
    }

    /// Where the key-value lines of a header table end: after the last plain entry, or after
    /// the header when it has none. `None` when the table has no header line to go under.
    fn insertion_point(&self, table: &Table, is_root: bool) -> Option<usize> {
        if let Some(end) = last_value_end(table) {
            return Some(line_next(&self.text, end - 1).max(end));
        }
        if is_root {
            return Some(self.after_leading_comments());
        }
        let header = table
            .span()
            .filter(|_| !table.is_implicit() && !table.is_dotted())?;
        Some(line_next(&self.text, header.end - 1))
    }

    fn after_leading_comments(&self) -> usize {
        let mut at = bom_len(&self.text);
        while at < self.text.len() {
            let next = line_next(&self.text, at);
            if !self.text[at..next].trim_start().starts_with('#') {
                break;
            }
            at = next;
        }
        at
    }

    /// The layout of the plain entry nearest the end of `table`, to copy.
    fn style(&self, table: &Table) -> (String, String) {
        let beside = table
            .iter()
            .filter_map(|(k, item)| {
                let key = table.key(k)?;
                let value = item.as_value()?;
                Some((key.span()?, value.span()?))
            })
            .last();
        match beside {
            Some((key, value)) => (
                indent_of(&self.text, key.start).to_owned(),
                self.text[key.end..value.start].to_owned(),
            ),
            None => (String::new(), " = ".to_owned()),
        }
    }

    fn insert_lines(&mut self, pos: usize, body: &str) -> Result<(), CodecError> {
        let eol = eol_of(&self.text);
        let unterminated =
            pos == self.text.len() && !self.text.is_empty() && !self.text.ends_with('\n');
        let insertion = if unterminated {
            format!("{eol}{body}")
        } else {
            format!("{body}{eol}")
        };
        splice(&mut self.text, pos..pos, &insertion);
        self.reparse()
    }

    /// A new `[a.b]` section at the end of the file holding one key.
    fn append_section(
        &mut self,
        header: &[String],
        key: &str,
        value: &str,
    ) -> Result<(), CodecError> {
        let eol = eol_of(&self.text);
        let unterminated = !self.text.is_empty() && !self.text.ends_with('\n');
        let mut tail = String::new();
        if unterminated {
            tail.push_str(eol);
        }
        if !self.text.is_empty()
            && self.blank_before_headers()
            && !self.text.ends_with("\n\n")
            && !self.text.ends_with("\r\n\r\n")
        {
            tail.push_str(eol);
        }
        let dotted = header
            .iter()
            .map(|s| bare_or_quoted(s))
            .collect::<Vec<_>>()
            .join(".");
        tail.push_str(&format!("[{dotted}]{eol}{} = {value}", bare_or_quoted(key)));
        if !unterminated {
            tail.push_str(eol);
        }
        let end = self.text.len();
        splice(&mut self.text, end..end, &tail);
        self.reparse()
    }

    /// Whether the file separates its sections with a blank line; a file with none starts so.
    fn blank_before_headers(&self) -> bool {
        let Some(at) = self.text.rfind("\n[") else {
            return !self.text.is_empty();
        };
        let before = &self.text[..at + 1];
        before.ends_with("\n\n") || before.ends_with("\r\n\r\n") || before.is_empty()
    }

    fn render_value(&self, value: &Value) -> Result<String, CodecError> {
        Ok(match value {
            Value::String(s) => quote(s),
            Value::Float(f) if f.is_nan() => "nan".to_owned(),
            Value::Float(f) if f.is_infinite() => if *f > 0.0 { "inf" } else { "-inf" }.to_owned(),
            other => scalar::render(other),
        })
    }
}

/// The last byte any plain entry of `table` (dotted-key ones included) occupies.
fn last_value_end(table: &Table) -> Option<usize> {
    table
        .iter()
        .filter_map(|(_, item)| match item {
            toml_edit::Item::Value(v) => v.span().map(|s| s.end),
            toml_edit::Item::Table(t) if t.is_dotted() => last_value_end(t),
            _ => None,
        })
        .max()
}

fn bare_or_quoted(key: &str) -> String {
    if !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        key.to_owned()
    } else {
        quote(key)
    }
}

fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Codec for TomlFile {
    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open(&self.file, text)?))
    }

    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Walk::Found(node) = self.walk(&segments)? else {
            return Ok(None);
        };
        match node
            .child(&key.key)
            .map_err(|e| self.refuse(e.span, e.message))?
        {
            Some(entry) => self.read(&entry, &key.key),
            None => Ok(None),
        }
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let rendered = self.render_value(value)?;
        let edit = match self.walk(&segments)? {
            Walk::Found(node) => match node
                .child(&key.key)
                .map_err(|e| self.refuse(e.span, e.message))?
            {
                Some(existing) => {
                    if !matches!(existing, Node::Scalar(_)) {
                        return Err(self.refuse(
                            existing.span(),
                            format!(
                                "`{}` holds {}; a plain value would replace it",
                                key.key,
                                existing.describe()
                            ),
                        ));
                    }
                    if Self::holds(&existing, value) {
                        return Ok(());
                    }
                    Edit::Replace(existing.span().unwrap_or(0..0))
                }
                None => match &node {
                    Node::Table(t) if !t.is_dotted() => {
                        self.add_to_table(t, segments.is_empty(), &segments, key, &rendered)?
                    }
                    other => {
                        return Err(self.refuse(
                            other.span(),
                            format!("cannot add `{}` to {}", key.key, other.describe()),
                        ));
                    }
                },
            },
            Walk::Missing { at, through_array } => {
                if through_array {
                    return Err(self.refuse(
                        at.span(),
                        "cannot add a section below an array of tables item",
                    ));
                }
                Edit::Section {
                    header: segments.clone(),
                }
            }
        };
        match edit {
            Edit::Replace(range) => splice(&mut self.text, range, &rendered),
            Edit::Lines(pos, body) => return self.insert_lines(pos, &body),
            Edit::Section { header } => return self.append_section(&header, &key.key, &rendered),
        }
        self.reparse()
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Walk::Found(node) = self.walk(&segments)? else {
            return Ok(());
        };
        let Some(entry) = node
            .child(&key.key)
            .map_err(|e| self.refuse(e.span, e.message))?
        else {
            return Ok(());
        };
        let span = entry.span().unwrap_or(0..0);
        if !matches!(entry, Node::Scalar(_)) {
            return Err(self.refuse(
                entry.span(),
                format!(
                    "`{}` holds {}; only plain values are removed",
                    key.key,
                    entry.describe()
                ),
            ));
        }
        if node.in_inline() {
            return Err(self.refuse(
                entry.span(),
                "removing an entry from an inline table or array is not supported",
            ));
        }
        let range = line_start(&self.text, span.start)
            ..line_next(&self.text, span.end.saturating_sub(1).max(span.start));
        splice(&mut self.text, range, "");
        self.reparse()
    }

    fn render(&self) -> &str {
        &self.text
    }
}

enum Edit {
    Replace(Range<usize>),
    Lines(usize, String),
    Section { header: Vec<String> },
}

impl TomlFile {
    fn add_to_table(
        &self,
        table: &Table,
        is_root: bool,
        segments: &[String],
        key: &NativeKey,
        rendered: &str,
    ) -> Result<Edit, CodecError> {
        match self.insertion_point(table, is_root) {
            Some(pos) => {
                let (indent, separator) = self.style(table);
                Ok(Edit::Lines(
                    pos,
                    format!("{indent}{}{separator}{rendered}", bare_or_quoted(&key.key)),
                ))
            }
            // An implicit table, such as `a` of a lone `[a.b]`, has no header to go under.
            None => Ok(Edit::Section {
                header: segments.to_vec(),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
