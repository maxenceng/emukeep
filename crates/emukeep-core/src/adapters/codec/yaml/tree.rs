//! A YAML file as an index of its block-style entries, each with the byte span of the lines it
//! occupies and of its plain value.
//!
//! This reads the subset real emulator configs use: block mappings and sequences, plain and
//! quoted scalars, comments. Flow collections (other than an empty `[]` or `{}`), anchors,
//! aliases, tags, multi-line scalars, tab indentation and several documents are refused with
//! their line, because an editor that guessed at them would damage the file.
//!
//! A file that is only read (a patch file RPCS3 ships) is parsed in reading mode, which also takes
//! flow lists, anchors and aliases: [`Node::Flow`] and [`Node::Shared`] come from it alone, and
//! nothing that edits a file ever sees them.

use std::collections::HashMap;
use std::rc::Rc;

use crate::adapters::codec::error::CodecError;
use crate::adapters::codec::text::{bom_len, line_of, trim_cr};

#[derive(Debug)]
pub(super) struct Block {
    /// The column of the keys or dashes.
    pub(super) indent: usize,
    pub(super) entries: Vec<Entry>,
}

#[derive(Debug)]
pub(super) struct Entry {
    /// `None` for a sequence item.
    pub(super) key: Option<String>,
    /// Start of the line the entry begins on.
    pub(super) start: usize,
    /// Where the key (or the item's content) begins.
    pub(super) key_at: usize,
    /// Just after the `:` (or `-`), where a missing value would be written.
    pub(super) after_colon: usize,
    /// After the last line the entry occupies, nested lines included.
    pub(super) end: usize,
    pub(super) node: Node,
}

#[derive(Debug)]
pub(super) enum Node {
    Map(Block),
    Seq(Block),
    Scalar(Scalar),
    /// A key with nothing after it.
    Null,
    /// `[]` or `{}`.
    EmptyFlow,
    /// A block scalar (`|` or `>`), which spans lines and is left alone.
    Literal,
    /// A file with no entries.
    Empty,
    /// A flow list, `[ a, b ]`, in a file that is only read.
    Flow(Vec<Node>),
    /// A value an anchor names, or an alias of it, in a file that is only read.
    Shared(Rc<Node>),
}

impl Node {
    pub(super) fn describe(&self) -> &'static str {
        match self {
            Self::Map(_) => "a mapping",
            Self::Seq(_) => "a list",
            Self::EmptyFlow => "an empty list or mapping",
            Self::Literal => "a multi-line text block",
            Self::Flow(_) => "a list",
            Self::Shared(inner) => inner.describe(),
            Self::Scalar(_) | Self::Null | Self::Empty => "a plain value",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    Plain,
    Single,
    Double,
}

#[derive(Debug)]
pub(super) struct Scalar {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) style: Style,
    /// The text the scalar stands for, quotes and escapes resolved.
    pub(super) text: String,
}

pub(super) fn parse(file: &str, text: &str) -> Result<Node, CodecError> {
    parse_in(file, text, false)
}

/// [`parse`] for a file that is only read: flow lists, anchors and aliases are taken too.
pub(super) fn parse_reading(file: &str, text: &str) -> Result<Node, CodecError> {
    parse_in(file, text, true)
}

fn parse_in(file: &str, text: &str, reading: bool) -> Result<Node, CodecError> {
    let lines = scan_lines(file, text)?;
    let mut p = Parser {
        file,
        text,
        lines,
        i: 0,
        reading,
        anchors: HashMap::new(),
    };
    let Some(first) = p.peek() else {
        return Ok(Node::Empty);
    };
    let indent = p.lines[first].indent;
    let (node, _) = p.block(indent)?;
    if let Some(extra) = p.peek() {
        return Err(p.error(
            extra,
            "unexpected content: the indentation does not match the lines above",
        ));
    }
    Ok(node)
}

struct L {
    start: usize,
    next: usize,
    indent: usize,
    /// Where the content begins, after the indentation.
    cstart: usize,
    /// Where the content ends, before the terminator.
    cend: usize,
    /// A blank line, a comment or a document marker: not part of the structure.
    skip: bool,
}

fn scan_lines(file: &str, text: &str) -> Result<Vec<L>, CodecError> {
    let mut lines = Vec::new();
    let mut at = 0;
    let mut seen_content = false;
    let mut seen_marker = false;
    let mut ended = false;
    let mut number = 0;
    while at < text.len() {
        number += 1;
        let next = text[at..].find('\n').map_or(text.len(), |n| at + n + 1);
        let end = if text[..next].ends_with('\n') {
            trim_cr(text, next - 1)
        } else {
            next
        };
        let begin = at + if at == 0 { bom_len(text) } else { 0 };
        let content = &text[begin..end];
        let spaces = content.len() - content.trim_start_matches(' ').len();
        let rest = &content[spaces..];
        let mut skip = rest.trim().is_empty() || rest.starts_with('#');
        if !skip && rest.starts_with('\t') {
            return Err(CodecError::at(
                file,
                number,
                "a tab indents this line; YAML only allows spaces",
            ));
        }
        if !skip && ended {
            return Err(CodecError::at(
                file,
                number,
                "several YAML documents in one file are not supported",
            ));
        }
        if !skip && spaces == 0 && rest.trim_end() == "..." {
            ended = true;
            skip = true;
        } else if !skip && spaces == 0 && (rest == "---" || rest.starts_with("--- ")) {
            if seen_content || seen_marker {
                return Err(CodecError::at(
                    file,
                    number,
                    "several YAML documents in one file are not supported",
                ));
            }
            seen_marker = true;
            skip = true;
        }
        if !skip && spaces == 0 && rest.starts_with('%') {
            return Err(CodecError::at(
                file,
                number,
                "YAML directives are not supported",
            ));
        }
        seen_content |= !skip;
        lines.push(L {
            // After the byte order mark, so removing the first line keeps it.
            start: begin,
            next,
            indent: spaces,
            cstart: begin + spaces,
            cend: end,
            skip,
        });
        at = next;
    }
    Ok(lines)
}

const FLOW_REFUSED: &str =
    "flow collections (`[...]`, `{...}`) are not supported; write the entries as a block";

/// Whether `value` is a flow collection with no entries, the only kind an edited file may hold.
fn is_empty_flow(value: &str) -> bool {
    value == "[]" || value == "{}"
}

struct Parser<'a> {
    file: &'a str,
    text: &'a str,
    lines: Vec<L>,
    i: usize,
    /// Whether flow lists, anchors and aliases are taken.
    reading: bool,
    /// The values the anchors read so far name.
    anchors: HashMap<String, Rc<Node>>,
}

impl Parser<'_> {
    fn error(&self, line: usize, message: &str) -> CodecError {
        CodecError::at(
            self.file,
            line_of(self.text, self.lines[line].start),
            message,
        )
    }

    /// The next line that is part of the structure, without consuming it.
    fn peek(&mut self) -> Option<usize> {
        while self.i < self.lines.len() && self.lines[self.i].skip {
            self.i += 1;
        }
        (self.i < self.lines.len()).then_some(self.i)
    }

    fn content(&self, line: usize) -> &str {
        let l = &self.lines[line];
        &self.text[l.cstart..l.cend]
    }

    fn is_dash(&self, line: usize) -> bool {
        let c = self.content(line);
        c == "-" || c.starts_with("- ")
    }

    /// A block mapping or sequence whose first line is the next structural line.
    fn block(&mut self, indent: usize) -> Result<(Node, usize), CodecError> {
        let Some(first) = self.peek() else {
            return Ok((Node::Null, 0));
        };
        if self.is_dash(first) {
            let (block, end) = self.sequence(indent)?;
            Ok((Node::Seq(block), end))
        } else {
            let (block, end) = self.mapping(indent)?;
            Ok((Node::Map(block), end))
        }
    }

    fn mapping(&mut self, indent: usize) -> Result<(Block, usize), CodecError> {
        let mut entries: Vec<Entry> = Vec::new();
        while let Some(ix) = self.peek() {
            let l = &self.lines[ix];
            if l.indent < indent {
                break;
            }
            if l.indent > indent || self.is_dash(ix) {
                return Err(self.error(ix, "the indentation does not match the keys above"));
            }
            entries.push(self.map_entry(ix, indent)?);
        }
        let end = entries.last().map_or(0, |e| e.end);
        Ok((Block { indent, entries }, end))
    }

    fn map_entry(&mut self, ix: usize, indent: usize) -> Result<Entry, CodecError> {
        let line = &self.lines[ix];
        let (start, cstart) = (line.start, line.cstart);
        // `{a: 1}` would otherwise read as a key named `{a`, and an edit beside it break the file.
        if !self.reading && self.text[cstart..line.cend].starts_with(['[', '{']) {
            return Err(self.error(ix, FLOW_REFUSED));
        }
        let Some((key, colon)) = split_key(&self.text[cstart..line.cend]) else {
            return Err(self.error(ix, "expected `key: value`"));
        };
        let after_colon = cstart + colon + 1;
        self.i = ix + 1;
        let (node, end) = self.value_after(ix, after_colon, indent)?;
        Ok(Entry {
            key: Some(key),
            start,
            key_at: cstart,
            after_colon,
            end,
            node,
        })
    }

    /// The value that follows `after` on line `ix`, or on the lines nested below it.
    fn value_after(
        &mut self,
        ix: usize,
        after: usize,
        indent: usize,
    ) -> Result<(Node, usize), CodecError> {
        let cend = self.lines[ix].cend;
        let rest = &self.text[after..cend];
        let mut vstart = after + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
        let anchor = self.anchor_at(ix, &mut vstart)?;
        let value = &self.text[vstart..cend];
        let (node, end) = if value.is_empty() || value.starts_with('#') {
            self.below(ix, indent)?
        } else {
            self.scalar(ix, vstart, indent)?
        };
        Ok(self.anchored(anchor, node, end))
    }

    /// Whether line `n`, the first below a key with nothing after it, holds the key's value itself
    /// rather than an entry: an empty `[]` or `{}` as RPCS3 writes it, or, in a file that is only
    /// read, any text, as an anchored note is written.
    fn is_lone_value(&self, n: usize) -> bool {
        let content = self.content(n);
        if self.reading {
            !self.is_dash(n) && split_key(content).is_none()
        } else {
            is_empty_flow(strip_comment(content))
        }
    }

    /// The value on the lines nested below line `ix`, which holds nothing after its key.
    fn below(&mut self, ix: usize, indent: usize) -> Result<(Node, usize), CodecError> {
        let end = self.lines[ix].next;
        match self.peek() {
            Some(n) if self.lines[n].indent > indent => {
                if self.is_lone_value(n) {
                    self.i = n + 1;
                    let at = self.lines[n].cstart;
                    return self.scalar(n, at, indent);
                }
                let child = self.lines[n].indent;
                self.block(child)
            }
            Some(n) if self.lines[n].indent == indent && self.is_dash(n) => {
                let (block, end) = self.sequence(indent)?;
                Ok((Node::Seq(block), end))
            }
            _ => Ok((Node::Null, end)),
        }
    }

    /// The anchor (`&name`) a value starts with, in a file that is read: `vstart` moves past it and
    /// the spaces after it.
    fn anchor_at(&self, ix: usize, vstart: &mut usize) -> Result<Option<String>, CodecError> {
        let cend = self.lines[ix].cend;
        if !self.reading || !self.text[*vstart..cend].starts_with('&') {
            return Ok(None);
        }
        let word = &self.text[*vstart + 1..cend];
        let length = word.find([' ', '\t']).unwrap_or(word.len());
        if length == 0 {
            return Err(self.error(ix, "an anchor has no name"));
        }
        let name = word[..length].to_owned();
        let after = &word[length..];
        *vstart = cend - after.trim_start_matches([' ', '\t']).len();
        Ok(Some(name))
    }

    /// `node` as the value of `anchor`, which later aliases name; `node` itself with no anchor.
    fn anchored(&mut self, anchor: Option<String>, node: Node, end: usize) -> (Node, usize) {
        let Some(name) = anchor else {
            return (node, end);
        };
        let shared = Rc::new(node);
        self.anchors.insert(name, Rc::clone(&shared));
        (Node::Shared(shared), end)
    }

    fn sequence(&mut self, indent: usize) -> Result<(Block, usize), CodecError> {
        let mut entries: Vec<Entry> = Vec::new();
        while let Some(ix) = self.peek() {
            let l = &self.lines[ix];
            if l.indent < indent || (l.indent == indent && !self.is_dash(ix)) {
                break;
            }
            if l.indent > indent {
                return Err(self.error(ix, "the indentation does not match the list items above"));
            }
            entries.push(self.seq_entry(ix, indent)?);
        }
        let end = entries.last().map_or(0, |e| e.end);
        Ok((Block { indent, entries }, end))
    }

    fn seq_entry(&mut self, ix: usize, indent: usize) -> Result<Entry, CodecError> {
        let (start, cstart, cend) = (
            self.lines[ix].start,
            self.lines[ix].cstart,
            self.lines[ix].cend,
        );
        let after_dash = cstart + 1;
        let rest = &self.text[after_dash..cend];
        let spaces = rest.len() - rest.trim_start_matches(' ').len();
        let item = after_dash + spaces;
        let content = &self.text[item..cend];
        self.i = ix + 1;
        let (node, end) = if content.is_empty() || content.starts_with('#') {
            self.value_after(ix, after_dash, indent)?
        } else if split_key(content).is_some() || content == "-" || content.starts_with("- ") {
            // The item's first line now reads as a line of its own at the item's column.
            self.lines[ix].indent = indent + 1 + spaces;
            self.lines[ix].cstart = item;
            self.i = ix;
            let column = self.lines[ix].indent;
            self.block(column)?
        } else {
            self.scalar(ix, item, indent)?
        };
        Ok(Entry {
            key: None,
            start,
            key_at: item,
            after_colon: after_dash,
            end,
            node,
        })
    }

    /// A scalar value starting at `vstart` of line `ix`, in a collection indented `indent`.
    fn scalar(
        &mut self,
        ix: usize,
        vstart: usize,
        indent: usize,
    ) -> Result<(Node, usize), CodecError> {
        let cend = self.lines[ix].cend;
        let next = self.lines[ix].next;
        let mut vstart = vstart;
        if let Some(name) = self.anchor_at(ix, &mut vstart)? {
            let (node, end) =
                if self.text[vstart..cend].is_empty() || self.text[vstart..cend].starts_with('#') {
                    self.below(ix, indent)?
                } else {
                    self.scalar(ix, vstart, indent)?
                };
            return Ok(self.anchored(Some(name), node, end));
        }
        let value = &self.text[vstart..cend];
        match value.as_bytes()[0] {
            q @ (b'"' | b'\'') => {
                let close = closing_quote(value, q).ok_or_else(|| {
                    self.error(
                        ix,
                        "a quoted value that runs over several lines is not supported",
                    )
                })?;
                let tail = value[close + 1..].trim_start_matches([' ', '\t']);
                if !(tail.is_empty() || tail.starts_with('#')) {
                    return Err(self.error(ix, "unexpected text after the quoted value"));
                }
                let (style, text) = if q == b'"' {
                    (Style::Double, unescape_double(&value[1..close]))
                } else {
                    (Style::Single, value[1..close].replace("''", "'"))
                };
                let node = Node::Scalar(Scalar {
                    start: vstart,
                    end: vstart + close + 1,
                    style,
                    text,
                });
                Ok((node, next))
            }
            b'|' | b'>' => {
                let mut end = next;
                while self.i < self.lines.len() {
                    let l = &self.lines[self.i];
                    let blank = self.text[l.cstart..l.cend].trim().is_empty();
                    if !blank && l.indent <= indent {
                        break;
                    }
                    if !blank {
                        end = l.next;
                    }
                    self.i += 1;
                }
                Ok((Node::Literal, end))
            }
            b'[' | b'{' => {
                let bare = strip_comment(value);
                if is_empty_flow(bare) {
                    Ok((Node::EmptyFlow, next))
                } else if self.reading && value.starts_with('[') {
                    self.flow_list(ix, vstart)
                } else {
                    Err(self.error(ix, FLOW_REFUSED))
                }
            }
            b'*' if self.reading => {
                let bare = strip_comment(value);
                let name = &bare[1..];
                match self.anchors.get(name) {
                    Some(shared) if !name.is_empty() => Ok((Node::Shared(Rc::clone(shared)), next)),
                    _ => Err(self.error(ix, &format!("the alias `{bare}` names no anchor above"))),
                }
            }
            b'&' | b'*' | b'!' => {
                Err(self.error(ix, "anchors, aliases and tags are not supported"))
            }
            _ => {
                let bare = strip_comment(value);
                let node = Node::Scalar(Scalar {
                    start: vstart,
                    end: vstart + bare.len(),
                    style: Style::Plain,
                    text: bare.to_owned(),
                });
                Ok((node, next))
            }
        }
    }
}

impl Parser<'_> {
    fn error_at(&self, at: usize, message: &str) -> CodecError {
        CodecError::at(self.file, line_of(self.text, at), message)
    }

    /// The flow list that starts at `vstart` of line `ix`, which may run over later lines, and
    /// where the line it ends on ends.
    fn flow_list(&mut self, ix: usize, vstart: usize) -> Result<(Node, usize), CodecError> {
        let mut at = vstart;
        let node = self.flow_items(&mut at)?;
        // The line the list closes on: what follows the bracket is a comment or nothing.
        let close = self
            .lines
            .partition_point(|line| line.next <= at)
            .min(self.lines.len() - 1)
            .max(ix);
        let tail = self.text[at..self.lines[close].cend].trim_start_matches([' ', '\t']);
        if !(tail.is_empty() || tail.starts_with('#')) {
            return Err(self.error_at(at, "unexpected text after the list"));
        }
        self.i = close + 1;
        Ok((node, self.lines[close].next))
    }

    /// The items of the flow list whose `[` is at `*at`; `*at` ends just after its `]`.
    fn flow_items(&self, at: &mut usize) -> Result<Node, CodecError> {
        let bytes = self.text.as_bytes();
        let opened = *at;
        *at += 1;
        let mut items = Vec::new();
        loop {
            while *at < bytes.len() && matches!(bytes[*at], b' ' | b'\t' | b'\r' | b'\n') {
                *at += 1;
            }
            let Some(&first) = bytes.get(*at) else {
                return Err(self.error_at(opened, "a flow list that is never closed"));
            };
            match first {
                b']' => {
                    *at += 1;
                    return Ok(Node::Flow(items));
                }
                b',' => return Err(self.error_at(*at, "a flow list has an empty item")),
                b'[' => items.push(self.flow_items(at)?),
                b'{' => {
                    return Err(self.error_at(*at, "flow mappings (`{...}`) are not supported"));
                }
                b'!' | b'&' => {
                    return Err(
                        self.error_at(*at, "anchors and tags are not supported inside a list")
                    );
                }
                b'*' => {
                    let end = self.text[*at..]
                        .find([',', ']', ' ', '\t', '\r', '\n'])
                        .map_or(self.text.len(), |n| *at + n);
                    let name = &self.text[*at + 1..end];
                    let Some(shared) = self.anchors.get(name) else {
                        return Err(self
                            .error_at(*at, &format!("the alias `*{name}` names no anchor above")));
                    };
                    items.push(Node::Shared(Rc::clone(shared)));
                    *at = end;
                }
                q @ (b'"' | b'\'') => {
                    let close = closing_quote(&self.text[*at..], q)
                        .ok_or_else(|| self.error_at(*at, "a quoted item that is never closed"))?;
                    let inner = &self.text[*at + 1..*at + close];
                    let (style, text) = if q == b'"' {
                        (Style::Double, unescape_double(inner))
                    } else {
                        (Style::Single, inner.replace("''", "'"))
                    };
                    items.push(Node::Scalar(Scalar {
                        start: *at,
                        end: *at + close + 1,
                        style,
                        text,
                    }));
                    *at += close + 1;
                }
                _ => {
                    let end = self.text[*at..]
                        .find([',', ']', '\n'])
                        .map_or(self.text.len(), |n| *at + n);
                    let text = self.text[*at..end].trim_end_matches([' ', '\t', '\r']);
                    items.push(Node::Scalar(Scalar {
                        start: *at,
                        end: *at + text.len(),
                        style: Style::Plain,
                        text: text.to_owned(),
                    }));
                    *at = end;
                }
            }
            while *at < bytes.len() && matches!(bytes[*at], b' ' | b'\t' | b'\r' | b'\n') {
                *at += 1;
            }
            match bytes.get(*at) {
                Some(b',') => *at += 1,
                Some(b']') => {}
                None => return Err(self.error_at(opened, "a flow list that is never closed")),
                _ => return Err(self.error_at(*at, "expected `,` or `]` in a flow list")),
            }
        }
    }
}

/// The value without a trailing ` # comment` or trailing spaces.
fn strip_comment(value: &str) -> &str {
    let cut = value
        .match_indices('#')
        .find(|(at, _)| *at > 0 && matches!(value.as_bytes()[at - 1], b' ' | b'\t'))
        .map_or(value.len(), |(at, _)| at);
    value[..cut].trim_end_matches([' ', '\t'])
}

/// The offset of the quote that closes the one `text` opens.
fn closing_quote(text: &str, quote: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quote == b'"' => i += 1,
            b'\'' if quote == b'\'' && bytes.get(i + 1) == Some(&b'\'') => i += 1,
            b if b == quote => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn unescape_double(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t' | '\t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('a') => out.push('\u{7}'),
            Some('b') => out.push('\u{8}'),
            Some('v') => out.push('\u{b}'),
            Some('f') => out.push('\u{c}'),
            Some('e') => out.push('\u{1b}'),
            Some('_') => out.push('\u{a0}'),
            Some('N') => out.push('\u{85}'),
            Some('L') => out.push('\u{2028}'),
            Some('P') => out.push('\u{2029}'),
            Some(width @ ('x' | 'u' | 'U')) => {
                let digits = match width {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let hex: String = chars.by_ref().take(digits).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(c) if hex.len() == digits => out.push(c),
                    _ => {
                        out.push('\\');
                        out.push(width);
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Splits `key: rest` into the key and the offset of its colon.
fn split_key(content: &str) -> Option<(String, usize)> {
    if let Some(q) = content.bytes().next().filter(|b| matches!(b, b'"' | b'\'')) {
        let close = closing_quote(content, q)?;
        let after = &content[close + 1..];
        let colon = close + 1 + (after.len() - after.trim_start_matches(' ').len());
        let tail = &content[colon..];
        if tail.starts_with(':') && (tail.len() == 1 || tail[1..].starts_with([' ', '\t'])) {
            let key = if q == b'"' {
                unescape_double(&content[1..close])
            } else {
                content[1..close].replace("''", "'")
            };
            return Some((key, colon));
        }
        return None;
    }
    let bytes = content.as_bytes();
    for (at, &b) in bytes.iter().enumerate() {
        if b == b'#' && at > 0 && matches!(bytes[at - 1], b' ' | b'\t') {
            return None;
        }
        if b == b':' && (at + 1 == bytes.len() || matches!(bytes[at + 1], b' ' | b'\t')) {
            let key = content[..at].trim_end_matches([' ', '\t']);
            return (!key.is_empty()).then(|| (key.to_owned(), at));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(text: &str) -> Node {
        parse("f.yml", text).unwrap()
    }

    #[test]
    fn a_nested_mapping_has_spans_per_entry() {
        let text = "Core:\n  PPU: Recompiler (LLVM) # note\n  SPU: 'x'\nVideo:\n  Res: 1\n";
        let Node::Map(b) = root(text) else {
            panic!("map")
        };
        assert_eq!(b.entries.len(), 2);
        let Node::Map(core) = &b.entries[0].node else {
            panic!("map")
        };
        let Node::Scalar(s) = &core.entries[0].node else {
            panic!("scalar")
        };
        assert_eq!(&text[s.start..s.end], "Recompiler (LLVM)");
        assert_eq!(
            &text[core.entries[1].start..core.entries[1].end],
            "  SPU: 'x'\n"
        );
        assert_eq!(
            &text[b.entries[0].start..b.entries[0].end],
            "Core:\n  PPU: Recompiler (LLVM) # note\n  SPU: 'x'\n"
        );
    }

    #[test]
    fn a_list_of_mappings_is_read_item_by_item() {
        let Node::Map(b) = root("items:\n  - a: 1\n    b: 2\n  - a: 3\n") else {
            panic!("map")
        };
        let Node::Seq(items) = &b.entries[0].node else {
            panic!("seq")
        };
        assert_eq!(items.entries.len(), 2);
        let Node::Map(first) = &items.entries[0].node else {
            panic!("map")
        };
        assert_eq!(first.entries.len(), 2);
    }

    #[test]
    fn a_list_at_the_keys_own_indent_is_read() {
        let Node::Map(b) = root("k:\n- 1\n- 2\nz: 3\n") else {
            panic!("map")
        };
        let Node::Seq(items) = &b.entries[0].node else {
            panic!("seq")
        };
        assert_eq!(items.entries.len(), 2);
        assert_eq!(b.entries.len(), 2);
    }

    #[test]
    fn what_is_not_supported_is_refused_with_its_line() {
        for (text, line) in [
            ("a: 1\nb: [1, 2]\n", 2),
            ("a: &x 1\n", 1),
            ("a: 1\n\tb: 2\n", 2),
            ("a: 1\n---\nb: 2\n", 2),
            ("a:\n  b: 1\n c: 2\n", 3),
            ("a: \"open\n", 1),
            ("a: 1\njust text\n", 2),
        ] {
            let err = parse("f.yml", text).unwrap_err();
            assert_eq!(err.line, Some(line), "{text:?}: {err}");
        }
    }

    #[test]
    fn an_end_marker_after_the_content_is_fine() {
        assert!(parse("f.yml", "a: 1\n...\n").is_ok());
        assert!(parse("f.yml", "a: 1\n...\nb: 2\n").is_err());
    }

    #[test]
    fn a_document_marker_at_the_top_and_block_scalars_are_fine() {
        let text = "---\nmsg: |\n  line one\n\n  line two\nnext: 1\n";
        let Node::Map(b) = root(text) else {
            panic!("map")
        };
        assert!(matches!(b.entries[0].node, Node::Literal));
        assert_eq!(&text[b.entries[1].start..b.entries[1].end], "next: 1\n");
    }
}
