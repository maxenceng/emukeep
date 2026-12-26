//! A YAML file read, never edited: what a patch file RPCS3 ships holds beyond what its own
//! config files do. Flow lists (`- [ be32, 0x…, 0x… ]`), anchors (`&name`) and the aliases that
//! use them (`*name`) are read; flow mappings with entries, tags and several documents are still
//! refused with their line.

use super::tree::{self, Node};
use crate::adapters::codec::error::CodecError;

/// A value of a YAML file, with every alias replaced by what it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YamlValue {
    /// A key with nothing after it, or a block text.
    Null,
    /// A scalar as the file spells it, quotes and escapes resolved.
    Scalar(String),
    List(Vec<YamlValue>),
    /// A mapping, its keys in file order. A key may repeat, as RPCS3's patch file repeats
    /// `Anchors:`.
    Map(Vec<(String, YamlValue)>),
}

impl YamlValue {
    /// The value of the first entry called `key`, when this is a mapping that has one.
    pub fn get(&self, key: &str) -> Option<&YamlValue> {
        match self {
            Self::Map(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The entries of a mapping, none for any other value.
    pub fn entries(&self) -> &[(String, YamlValue)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    /// The items of a list, none for any other value.
    pub fn items(&self) -> &[YamlValue] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    /// The text of a scalar.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Scalar(text) => Some(text),
            _ => None,
        }
    }
}

/// The YAML text `text` of the logical file `file`, read. The values under a key called in `skip`
/// are read for their syntax but not kept (`Null` stands in), so a reader that wants a few keys
/// of a megabytes-long file does not hold the rest.
pub fn read_yaml(file: &str, text: &str, skip: &[&str]) -> Result<YamlValue, CodecError> {
    Ok(value(&tree::parse_reading(file, text)?, skip))
}

fn value(node: &Node, skip: &[&str]) -> YamlValue {
    match node {
        Node::Map(block) => YamlValue::Map(
            block
                .entries
                .iter()
                .map(|entry| {
                    let key = entry.key.clone().unwrap_or_default();
                    let kept = if skip.contains(&key.as_str()) {
                        YamlValue::Null
                    } else {
                        value(&entry.node, skip)
                    };
                    (key, kept)
                })
                .collect(),
        ),
        Node::Seq(block) => {
            YamlValue::List(block.entries.iter().map(|e| value(&e.node, skip)).collect())
        }
        Node::Flow(items) => YamlValue::List(items.iter().map(|item| value(item, skip)).collect()),
        Node::Scalar(scalar) => YamlValue::Scalar(scalar.text.clone()),
        Node::Shared(inner) => value(inner, skip),
        Node::EmptyFlow => YamlValue::List(Vec::new()),
        Node::Null | Node::Literal | Node::Empty => YamlValue::Null,
    }
}

#[cfg(test)]
mod tests;
