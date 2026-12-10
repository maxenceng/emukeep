//! Following a section path through a parsed TOML document.

use std::ops::Range;

use toml_edit::{Array, ArrayOfTables, InlineTable, Item, Table, Value as TValue};

use crate::adapters::codec::path;

/// What sits at a point of the document.
#[derive(Clone, Copy)]
pub(super) enum Node<'a> {
    Table(&'a Table),
    Aot(&'a ArrayOfTables),
    Inline(&'a InlineTable),
    Array(&'a Array),
    Scalar(&'a TValue),
}

/// A refusal found while walking, with where it was found.
pub(super) struct Refusal {
    pub(super) span: Option<Range<usize>>,
    pub(super) message: String,
}

pub(super) enum Walk<'a> {
    Found(Node<'a>),
    /// The path stops at a table that lacks the next segment.
    Missing {
        at: Node<'a>,
        through_array: bool,
    },
}

impl<'a> Node<'a> {
    fn of_item(item: &'a Item) -> Option<Self> {
        match item {
            Item::Table(t) => Some(Self::Table(t)),
            Item::ArrayOfTables(a) => Some(Self::Aot(a)),
            Item::Value(v) => Some(Self::of_value(v)),
            Item::None => None,
        }
    }

    fn of_value(value: &'a TValue) -> Self {
        match value {
            TValue::InlineTable(t) => Self::Inline(t),
            TValue::Array(a) => Self::Array(a),
            v => Self::Scalar(v),
        }
    }

    pub(super) fn span(&self) -> Option<Range<usize>> {
        match self {
            Self::Table(t) => t.span(),
            Self::Aot(a) => a.span(),
            Self::Inline(t) => t.span(),
            Self::Array(a) => a.span(),
            Self::Scalar(v) => v.span(),
        }
    }

    pub(super) fn describe(&self) -> &'static str {
        match self {
            Self::Table(_) => "a table",
            Self::Aot(_) => "an array of tables",
            Self::Inline(_) => "an inline table",
            Self::Array(_) => "an array",
            Self::Scalar(_) => "a plain value",
        }
    }

    /// True when entries of this node sit inside `{ }` or `[ ]`, not on lines of their own.
    pub(super) fn in_inline(&self) -> bool {
        matches!(self, Self::Inline(_) | Self::Array(_))
    }

    /// The entry called `name` (or the item numbered so), or `None` when there is none.
    pub(super) fn child(&self, name: &str) -> Result<Option<Node<'a>>, Refusal> {
        match self {
            Self::Table(t) => Ok(t.get(name).and_then(Node::of_item)),
            Self::Inline(t) => Ok(t.get(name).map(Node::of_value)),
            Self::Array(a) => Self::nth(self, name, a.get(index(name)?).map(Node::of_value)),
            Self::Aot(a) => {
                let found = a.get(index(name)?).map(Node::Table);
                Self::nth(self, name, found)
            }
            Self::Scalar(v) => Err(Refusal {
                span: v.span(),
                message: format!("the path runs through a plain value where `{name}` was expected"),
            }),
        }
    }

    fn nth(&self, name: &str, found: Option<Node<'a>>) -> Result<Option<Node<'a>>, Refusal> {
        found.map(Some).ok_or_else(|| Refusal {
            span: self.span(),
            message: format!("{} has no item `{name}`", self.describe()),
        })
    }
}

fn index(name: &str) -> Result<usize, Refusal> {
    path::index(name).ok_or_else(|| Refusal {
        span: None,
        message: format!("`{name}` is not an item number"),
    })
}

pub(super) fn walk<'a>(root: &'a Item, segments: &'a [String]) -> Result<Walk<'a>, Refusal> {
    let mut node = root.as_table().map_or_else(
        || {
            Err(Refusal {
                span: None,
                message: "the document root is not a table".to_owned(),
            })
        },
        |t| Ok(Node::Table(t)),
    )?;
    let mut through_array = false;
    for segment in segments {
        match node.child(segment) {
            Ok(Some(next)) => {
                through_array |= matches!(node, Node::Aot(_) | Node::Array(_));
                node = next;
            }
            Ok(None) if matches!(node, Node::Table(_)) => {
                return Ok(Walk::Missing {
                    at: node,
                    through_array,
                });
            }
            Ok(None) => unreachable_missing(&node, segment)?,
            Err(refusal) => return Err(refusal),
        }
    }
    Ok(Walk::Found(node))
}

/// Only tables report a missing entry; the other nodes refuse a bad item themselves.
fn unreachable_missing(node: &Node<'_>, segment: &str) -> Result<(), Refusal> {
    Err(Refusal {
        span: node.span(),
        message: format!(
            "{} has no entry `{segment}` and cannot take one",
            node.describe()
        ),
    })
}
