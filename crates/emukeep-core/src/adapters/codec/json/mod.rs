//! The JSON codec: key order, layout and every byte outside the edited value are kept, and only
//! the keys named change (Ryubing's `version`, for one, is never raised).

mod edit;
mod tree;
mod walk;

pub use walk::{JsonString, json_strings};

use crate::intent::{NativeKey, Value};

use super::error::CodecError;
use super::path;
use super::text::{line_of, splice};
use super::{Codec, scalar};
use tree::{Container, Kind, Node};

pub(super) struct JsonFile {
    file: String,
    text: String,
    root: Node,
}

/// Where a section path leads.
enum Walk<'a> {
    Found(&'a Node),
    /// The path stops at an object that lacks the next segment.
    Missing {
        at: &'a Node,
        rest: &'a [String],
    },
}

impl JsonFile {
    pub(super) fn open(file: &str, text: &str) -> Result<Self, CodecError> {
        Ok(Self {
            file: file.to_owned(),
            text: text.to_owned(),
            root: tree::parse(file, text)?,
        })
    }

    fn reparse(&mut self) -> Result<(), CodecError> {
        self.root = tree::parse(&self.file, &self.text)?;
        Ok(())
    }

    fn line(&self, offset: usize) -> usize {
        line_of(&self.text, offset)
    }

    /// The member of `container` called `name` (or the array item `name` counts), refusing a
    /// name that appears twice.
    fn member(&self, container: &Container, name: &str) -> Result<Option<usize>, CodecError> {
        if let Some(index) = path::index(name)
            .filter(|_| container.members.first().is_some_and(|m| m.name.is_none()))
        {
            return Ok((index < container.members.len()).then_some(index));
        }
        let mut found: Option<usize> = None;
        for (ix, m) in container.members.iter().enumerate() {
            if m.name.as_deref() != Some(name) {
                continue;
            }
            if let Some(first) = found {
                return Err(CodecError::between(
                    &self.file,
                    self.line(container.members[first].start),
                    self.line(m.start),
                    format!("`{name}` appears twice in the same object"),
                ));
            }
            found = Some(ix);
        }
        Ok(found)
    }

    fn walk<'a>(&'a self, segments: &'a [String]) -> Result<Walk<'a>, CodecError> {
        let mut node = &self.root;
        for (depth, segment) in segments.iter().enumerate() {
            match &node.kind {
                Kind::Object(c) | Kind::Array(c) => match self.member(c, segment)? {
                    Some(ix) => node = &c.members[ix].value,
                    None if matches!(node.kind, Kind::Object(_)) => {
                        return Ok(Walk::Missing {
                            at: node,
                            rest: &segments[depth..],
                        });
                    }
                    None => {
                        return Err(CodecError::at(
                            &self.file,
                            self.line(node.start),
                            format!("the array has no item `{segment}`"),
                        ));
                    }
                },
                other => {
                    return Err(CodecError::at(
                        &self.file,
                        self.line(node.start),
                        format!(
                            "the path runs through {} where `{segment}` was expected",
                            other.describe()
                        ),
                    ));
                }
            }
        }
        Ok(Walk::Found(node))
    }

    fn container_of<'a>(&self, node: &'a Node) -> Result<&'a Container, CodecError> {
        match &node.kind {
            Kind::Object(c) | Kind::Array(c) => Ok(c),
            other => Err(CodecError::at(
                &self.file,
                self.line(node.start),
                format!(
                    "the path runs through {}, which holds no entries",
                    other.describe()
                ),
            )),
        }
    }

    fn render_value(&self, value: &Value) -> Result<String, CodecError> {
        match value {
            Value::String(s) => Ok(edit::quote(s)),
            Value::Float(f) if !f.is_finite() => Err(CodecError::new(
                &self.file,
                "JSON has no way to write an infinite or NaN number",
            )),
            other => Ok(scalar::render(other)),
        }
    }

    fn holds(&self, node: &Node, value: &Value) -> bool {
        match (&node.kind, value) {
            (Kind::String(s), Value::String(v)) => s == v,
            (Kind::Bool(b), Value::Boolean(v)) => b == v,
            (Kind::Number(n), Value::Integer(_) | Value::Float(_)) => {
                super::scalar::same_as_text(value, n)
            }
            _ => false,
        }
    }

    fn read(node: &Node) -> Option<Value> {
        match &node.kind {
            Kind::String(s) => Some(Value::String(s.clone())),
            Kind::Bool(b) => Some(Value::Boolean(*b)),
            Kind::Number(n) => Some(match n.parse::<i64>() {
                Ok(i) if i.to_string() == *n => Value::Integer(i),
                _ => Value::Float(n.parse().unwrap_or(f64::NAN)),
            }),
            _ => None,
        }
    }
}

/// Every plain value below `node`, as the key that reads it: the path to its object and its name.
/// An array's items are named by their position, and an array of objects is walked into.
fn leaves(node: &Node, path: &mut Vec<String>, found: &mut Vec<NativeKey>) {
    let (Kind::Object(container) | Kind::Array(container)) = &node.kind else {
        return;
    };
    let escape = |name: &str| name.replace('~', "~0").replace('/', "~1");
    for (position, member) in container.members.iter().enumerate() {
        let name = member.name.clone().unwrap_or_else(|| position.to_string());
        match &member.value.kind {
            Kind::Object(_) | Kind::Array(_) => {
                path.push(escape(&name));
                leaves(&member.value, path, found);
                path.pop();
            }
            Kind::Null => {}
            _ => found.push(NativeKey::new(
                "",
                (!path.is_empty()).then(|| path.join("/")).as_deref(),
                &name,
            )),
        }
    }
}

impl Codec for JsonFile {
    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open(&self.file, text)?))
    }

    fn keys(&self) -> Vec<NativeKey> {
        let mut found = Vec::new();
        leaves(&self.root, &mut Vec::new(), &mut found);
        found
    }

    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Walk::Found(node) = self.walk(&segments)? else {
            return Ok(None);
        };
        let container = self.container_of(node)?;
        let Some(ix) = self.member(container, &key.key)? else {
            return Ok(None);
        };
        let value = &container.members[ix].value;
        match &value.kind {
            Kind::Object(_) | Kind::Array(_) => Err(CodecError::at(
                &self.file,
                self.line(value.start),
                format!(
                    "`{}` holds {}, not a plain value",
                    key.key,
                    value.kind.describe()
                ),
            )),
            _ => Ok(Self::read(value)),
        }
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let rendered = self.render_value(value)?;
        let (range, with) = match self.walk(&segments)? {
            Walk::Found(node) => {
                let container = self.container_of(node)?;
                match self.member(container, &key.key)? {
                    Some(ix) => {
                        let existing = &container.members[ix].value;
                        if matches!(existing.kind, Kind::Object(_) | Kind::Array(_)) {
                            return Err(CodecError::at(
                                &self.file,
                                self.line(existing.start),
                                format!(
                                    "`{}` holds {}; a plain value would replace it",
                                    key.key,
                                    existing.kind.describe()
                                ),
                            ));
                        }
                        if self.holds(existing, value) {
                            return Ok(());
                        }
                        (existing.start..existing.end, rendered)
                    }
                    None if matches!(node.kind, Kind::Array(_)) => {
                        return Err(CodecError::at(
                            &self.file,
                            self.line(node.start),
                            format!("the array has no item `{}`", key.key),
                        ));
                    }
                    None => {
                        let layout = edit::Layout::of(&self.text, container);
                        let member = layout.member(Some(&key.key), &rendered);
                        edit::append(&self.text, container, &layout, &member)
                    }
                }
            }
            Walk::Missing { at, rest } => {
                let container = self.container_of(at)?;
                let layout = edit::Layout::of(&self.text, container);
                let indent = if layout.multiline {
                    layout.indent.clone()
                } else {
                    String::new()
                };
                let nested = layout.nested(&rest[1..], (&key.key, &rendered), &indent);
                let member = layout.member(Some(&rest[0]), &nested);
                edit::append(&self.text, container, &layout, &member)
            }
        };
        splice(&mut self.text, range, &with);
        self.reparse()
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Walk::Found(node) = self.walk(&segments)? else {
            return Ok(());
        };
        let container = self.container_of(node)?;
        let Some(ix) = self.member(container, &key.key)? else {
            return Ok(());
        };
        let range = edit::removal(&self.text, container, ix);
        splice(&mut self.text, range, "");
        self.reparse()
    }

    /// The list is a JSON array of strings, laid out as the object it goes in lays out its members.
    fn set_list(&mut self, key: &NativeKey, items: &[String]) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let rendered = format!(
            "[{}]",
            items
                .iter()
                .map(|item| edit::quote(item))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let (range, with) = match self.walk(&segments)? {
            Walk::Found(node) => {
                let container = self.container_of(node)?;
                match self.member(container, &key.key)? {
                    Some(ix) => {
                        let existing = &container.members[ix].value;
                        let Kind::Array(list) = &existing.kind else {
                            return Err(CodecError::at(
                                &self.file,
                                self.line(existing.start),
                                format!(
                                    "`{}` holds {}, not a list",
                                    key.key,
                                    existing.kind.describe()
                                ),
                            ));
                        };
                        let held: Vec<Option<&str>> = list
                            .members
                            .iter()
                            .map(|member| match &member.value.kind {
                                Kind::String(text) => Some(text.as_str()),
                                _ => None,
                            })
                            .collect();
                        if held.len() == items.len()
                            && held.iter().zip(items).all(|(had, want)| *had == Some(want))
                        {
                            return Ok(());
                        }
                        (existing.start..existing.end, rendered)
                    }
                    None if matches!(node.kind, Kind::Array(_)) => {
                        return Err(CodecError::at(
                            &self.file,
                            self.line(node.start),
                            format!("the array has no item `{}`", key.key),
                        ));
                    }
                    None => {
                        let layout = edit::Layout::of(&self.text, container);
                        let member = layout.member(Some(&key.key), &rendered);
                        edit::append(&self.text, container, &layout, &member)
                    }
                }
            }
            Walk::Missing { at, rest } => {
                let container = self.container_of(at)?;
                let layout = edit::Layout::of(&self.text, container);
                let indent = if layout.multiline {
                    layout.indent.clone()
                } else {
                    String::new()
                };
                let nested = layout.nested(&rest[1..], (&key.key, &rendered), &indent);
                let member = layout.member(Some(&rest[0]), &nested);
                edit::append(&self.text, container, &layout, &member)
            }
        };
        splice(&mut self.text, range, &with);
        self.reparse()
    }

    fn push_object(&mut self, section: &str) -> Result<(), CodecError> {
        let segments = path::segments(Some(section));
        let Walk::Found(node) = self.walk(&segments)? else {
            return Err(CodecError::new(
                &self.file,
                format!("`{section}` is not in the file"),
            ));
        };
        let Kind::Array(container) = &node.kind else {
            return Err(CodecError::at(
                &self.file,
                self.line(node.start),
                format!("`{section}` holds {}, not a list", node.kind.describe()),
            ));
        };
        let layout = edit::Layout::of(&self.text, container);
        let (range, with) = edit::append(&self.text, container, &layout, "{}");
        splice(&mut self.text, range, &with);
        self.reparse()
    }

    fn render(&self) -> &str {
        &self.text
    }
}

#[cfg(test)]
mod tests;
