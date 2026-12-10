//! The text YAML edits write: scalars, keys, and the indentation of the file around them.

use crate::adapters::codec::error::CodecError;
use crate::adapters::codec::scalar;
use crate::intent::Value;

use super::tree::{Block, Node, Style};

/// A value as a scalar, in the quoting style of the one it replaces when that can hold it.
pub(super) fn value(value: &Value, style: Style) -> Result<String, CodecError> {
    match value {
        Value::String(s) => Ok(string(s, style)),
        Value::Float(f) if f.is_nan() => Ok(".nan".to_owned()),
        Value::Float(f) if f.is_infinite() => {
            Ok(if *f > 0.0 { ".inf" } else { "-.inf" }.to_owned())
        }
        other => Ok(scalar::render(other)),
    }
}

fn string(s: &str, style: Style) -> String {
    let single_ok = !s.chars().any(char::is_control);
    match style {
        Style::Single if single_ok => format!("'{}'", s.replace('\'', "''")),
        Style::Double => double(s),
        _ if plain_safe(s) => s.to_owned(),
        _ => double(s),
    }
}

fn double(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether the text can be written bare without changing the structure of the line.
fn structurally_safe(s: &str) -> bool {
    let Some(first) = s.chars().next() else {
        return false;
    };
    if "?:,[]{}#&*!|>'\"%@`".contains(first)
        || (first == '-' && (s.len() == 1 || s[1..].starts_with(' ')))
    {
        return false;
    }
    if s.starts_with(' ')
        || s.ends_with([' ', ':'])
        || s.contains(": ")
        || s.contains(" #")
        || s.chars().any(char::is_control)
    {
        return false;
    }
    true
}

/// Whether the text reads back as the same string when written bare.
fn plain_safe(s: &str) -> bool {
    if !structurally_safe(s) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "null" | "~" | "true" | "false" | "yes" | "no" | "on" | "off" | "y" | "n"
    ) {
        return false;
    }
    matches!(scalar::infer(s), Value::String(_)) && s.parse::<f64>().is_err()
}

/// A mapping key, bare when it reads back unchanged.
pub(super) fn key(k: &str) -> String {
    if structurally_safe(k) {
        k.to_owned()
    } else {
        double(k)
    }
}

/// The text between a colon and its value in the last plain entry of `block`: copied for a
/// new one.
pub(super) fn separator(text: &str, block: &Block) -> String {
    block
        .entries
        .iter()
        .rev()
        .find_map(|e| match &e.node {
            Node::Scalar(s) if e.key.is_some() => Some(text[e.after_colon..s.start].to_owned()),
            _ => None,
        })
        .filter(|sep| !sep.is_empty())
        .unwrap_or_else(|| " ".to_owned())
}

/// How far a nested mapping is indented below its parent in this file.
pub(super) fn indent_unit(root: &Node) -> usize {
    fn first_step(block: &Block) -> Option<usize> {
        for entry in &block.entries {
            if let Node::Map(child) | Node::Seq(child) = &entry.node {
                if child.indent > block.indent && entry.key.is_some() {
                    return Some(child.indent - block.indent);
                }
                if let Some(step) = first_step(child) {
                    return Some(step);
                }
            }
        }
        None
    }
    match root {
        Node::Map(b) | Node::Seq(b) => first_step(b).unwrap_or(2),
        _ => 2,
    }
}
