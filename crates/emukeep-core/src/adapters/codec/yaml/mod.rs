//! The YAML codec for block-style files, the kind RPCS3 and ES-DE write. See [`tree`] for what
//! is read and what is refused.

mod read;
mod render;
mod tree;

pub use read::{YamlValue, read_yaml};

use crate::intent::{NativeKey, Value};

use super::error::CodecError;
use super::path;
use super::text::{eol_of, line_of, splice};
use super::{Codec, scalar};
use tree::{Block, Entry, Node, Scalar, Style};

pub(super) struct YamlFile {
    file: String,
    text: String,
    root: Node,
}

/// What an edit does to the text.
enum Plan {
    Nothing,
    Replace(std::ops::Range<usize>, String),
    Insert(usize, Vec<String>),
}

/// Where a section path leads.
enum Spot<'a> {
    /// A mapping or list whose entries the key addresses.
    Block(&'a Block),
    /// A place where a new mapping can be written: below a key that has no value, or in an
    /// empty file. `rest` are the sections still to create.
    Hole {
        pos: usize,
        indent: usize,
        rest: &'a [String],
    },
    /// The path stops at a mapping that lacks the next segment.
    Missing {
        block: &'a Block,
        rest: &'a [String],
    },
}

impl YamlFile {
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

    fn refuse(&self, at: usize, message: impl Into<String>) -> CodecError {
        CodecError::at(&self.file, line_of(&self.text, at), message)
    }

    /// The entry of `block` called `name` (or the list item numbered so).
    fn entry<'a>(
        &self,
        block: &'a Block,
        name: &str,
        is_seq: bool,
    ) -> Result<Option<&'a Entry>, CodecError> {
        if is_seq {
            let Some(ix) = path::index(name) else {
                return Err(CodecError::new(
                    &self.file,
                    format!("`{name}` is not a list item number"),
                ));
            };
            return block
                .entries
                .get(ix)
                .map(Some)
                .ok_or_else(|| CodecError::new(&self.file, format!("the list has no item {ix}")));
        }
        let mut found: Option<&Entry> = None;
        for entry in block
            .entries
            .iter()
            .filter(|e| e.key.as_deref() == Some(name))
        {
            if let Some(first) = found {
                return Err(CodecError::between(
                    &self.file,
                    line_of(&self.text, first.start),
                    line_of(&self.text, entry.start),
                    format!("`{name}` appears twice in the same mapping"),
                ));
            }
            found = Some(entry);
        }
        Ok(found)
    }

    fn walk<'a>(&'a self, segments: &'a [String]) -> Result<Spot<'a>, CodecError> {
        let mut node = &self.root;
        let mut parent: Option<(&Entry, &Block)> = None;
        for (depth, segment) in segments.iter().enumerate() {
            match node {
                Node::Map(b) | Node::Seq(b) => {
                    let is_seq = matches!(node, Node::Seq(_));
                    match self.entry(b, segment, is_seq)? {
                        Some(e) => {
                            parent = Some((e, b));
                            node = &e.node;
                        }
                        None => {
                            return Ok(Spot::Missing {
                                block: b,
                                rest: &segments[depth..],
                            });
                        }
                    }
                }
                Node::Null | Node::Empty => return Ok(self.hole(node, parent, &segments[depth..])),
                other => {
                    let at = parent.map_or(0, |(e, _)| e.start);
                    return Err(self.refuse(
                        at,
                        format!(
                            "the path runs through {} where `{segment}` was expected",
                            other.describe()
                        ),
                    ));
                }
            }
        }
        match node {
            Node::Map(b) | Node::Seq(b) => Ok(Spot::Block(b)),
            Node::Null | Node::Empty => Ok(self.hole(node, parent, &[])),
            other => Err(self.refuse(
                parent.map_or(0, |(e, _)| e.start),
                format!(
                    "the path runs through {}, which holds no entries",
                    other.describe()
                ),
            )),
        }
    }

    fn hole<'a>(
        &self,
        node: &Node,
        parent: Option<(&Entry, &Block)>,
        rest: &'a [String],
    ) -> Spot<'a> {
        match (node, parent) {
            (Node::Null, Some((entry, block))) => Spot::Hole {
                pos: entry.end,
                indent: block.indent + render::indent_unit(&self.root),
                rest,
            },
            _ => Spot::Hole {
                pos: self.text.len(),
                indent: 0,
                rest,
            },
        }
    }

    fn holds(scalar: &Scalar, value: &Value) -> bool {
        match scalar.style {
            Style::Plain => {
                if is_null(&scalar.text) {
                    return false;
                }
                scalar::same(&scalar::infer(&scalar.text), value)
            }
            Style::Single | Style::Double => matches!(value, Value::String(s) if *s == scalar.text),
        }
    }

    fn insert_lines(&mut self, pos: usize, lines: &[String]) -> Result<(), CodecError> {
        let eol = eol_of(&self.text);
        let joined = lines.join(eol);
        let unterminated =
            pos == self.text.len() && !self.text.is_empty() && !self.text.ends_with('\n');
        let insertion = if unterminated {
            format!("{eol}{joined}")
        } else {
            format!("{joined}{eol}")
        };
        splice(&mut self.text, pos..pos, &insertion);
        self.reparse()
    }

    fn plan_set(&self, key: &NativeKey, value: &Value) -> Result<Plan, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let new = render::value(value, Style::Plain)?;
        match self.walk(&segments)? {
            Spot::Block(block) => {
                let is_seq = block.entries.first().is_some_and(|e| e.key.is_none());
                match self.entry(block, &key.key, is_seq)? {
                    Some(entry) => match &entry.node {
                        Node::Scalar(s) if Self::holds(s, value) => Ok(Plan::Nothing),
                        Node::Scalar(s) => Ok(Plan::Replace(
                            s.start..s.end,
                            render::value(value, s.style)?,
                        )),
                        Node::Null => Ok(Plan::Replace(
                            entry.after_colon..entry.after_colon,
                            format!(" {new}"),
                        )),
                        other => Err(self.refuse(
                            entry.start,
                            format!(
                                "`{}` holds {}; a plain value would replace it",
                                key.key,
                                other.describe()
                            ),
                        )),
                    },
                    None if is_seq => Err(CodecError::new(
                        &self.file,
                        format!("the list has no item `{}`", key.key),
                    )),
                    None => Ok(self.append(block, &[], key, &new)),
                }
            }
            Spot::Hole { pos, indent, rest } => Ok(Plan::Insert(
                pos,
                self.chain(indent, rest, &key.key, &new, " "),
            )),
            Spot::Missing { block, rest } => {
                if block.entries.first().is_some_and(|e| e.key.is_none()) {
                    return Err(CodecError::new(
                        &self.file,
                        format!("the list has no item `{}`", rest[0]),
                    ));
                }
                Ok(self.append(block, rest, key, &new))
            }
        }
    }

    /// The lines that add `key` (below the sections `rest`) after the last entry of `block`.
    fn append(&self, block: &Block, rest: &[String], key: &NativeKey, new: &str) -> Plan {
        let pos = block.entries.last().map_or(self.text.len(), |e| e.end);
        let separator = render::separator(&self.text, block);
        Plan::Insert(
            pos,
            self.chain(block.indent, rest, &key.key, new, &separator),
        )
    }

    /// The lines of `rest` sections nested at `indent`, ending in `key: value`.
    fn chain(
        &self,
        indent: usize,
        rest: &[String],
        key: &str,
        value: &str,
        separator: &str,
    ) -> Vec<String> {
        let unit = render::indent_unit(&self.root);
        let mut lines = Vec::new();
        for (depth, section) in rest.iter().enumerate() {
            lines.push(format!(
                "{}{}:",
                " ".repeat(indent + depth * unit),
                render::key(section)
            ));
        }
        lines.push(format!(
            "{}{}:{separator}{value}",
            " ".repeat(indent + rest.len() * unit),
            render::key(key)
        ));
        lines
    }
}

fn is_null(text: &str) -> bool {
    matches!(text, "" | "~" | "null" | "Null" | "NULL")
}

impl Codec for YamlFile {
    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open(&self.file, text)?))
    }

    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Spot::Block(block) = self.walk(&segments)? else {
            return Ok(None);
        };
        let Some(entry) = self.entry(
            block,
            &key.key,
            block.entries.first().is_some_and(|e| e.key.is_none()),
        )?
        else {
            return Ok(None);
        };
        match &entry.node {
            Node::Scalar(s) => Ok(match s.style {
                Style::Plain if is_null(&s.text) => None,
                Style::Plain => Some(scalar::infer(&s.text)),
                _ => Some(Value::String(s.text.clone())),
            }),
            Node::Null => Ok(None),
            other => Err(self.refuse(
                entry.start,
                format!(
                    "`{}` holds {}, not a plain value",
                    key.key,
                    other.describe()
                ),
            )),
        }
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        match self.plan_set(key, value)? {
            Plan::Nothing => Ok(()),
            Plan::Replace(range, with) => {
                splice(&mut self.text, range, &with);
                self.reparse()
            }
            Plan::Insert(pos, lines) => self.insert_lines(pos, &lines),
        }
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Spot::Block(block) = self.walk(&segments)? else {
            return Ok(());
        };
        let is_seq = block.entries.first().is_some_and(|e| e.key.is_none());
        let Some(entry) = self.entry(block, &key.key, is_seq)? else {
            return Ok(());
        };
        if self.text[entry.start..entry.key_at].contains('-') && !is_seq {
            return Err(self.refuse(
                entry.start,
                "the first key of a list item cannot be removed on its own",
            ));
        }
        let range = entry.start..entry.end;
        splice(&mut self.text, range, "");
        self.reparse()
    }

    fn render(&self) -> &str {
        &self.text
    }
}

#[cfg(test)]
mod tests;
