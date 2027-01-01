use super::tree::{self, Node};
use crate::adapters::codec::error::CodecError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YamlValue {
    Null,
    Scalar(String),
    List(Vec<YamlValue>),
    Map(Vec<(String, YamlValue)>),
}

impl YamlValue {
    pub fn get(&self, key: &str) -> Option<&YamlValue> {
        match self {
            Self::Map(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn entries(&self) -> &[(String, YamlValue)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[YamlValue] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Scalar(text) => Some(text),
            _ => None,
        }
    }
}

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
