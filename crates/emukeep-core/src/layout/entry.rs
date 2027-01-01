use std::collections::BTreeMap;

use super::Element;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Nintendo {
    #[default]
    Positions,
    Labels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Pad,
    Dsu,
    Off,
}

impl Motion {
    pub const ALL: [Self; 3] = [Self::Pad, Self::Dsu, Self::Off];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|motion| motion.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pad => "pad",
            Self::Dsu => "dsu",
            Self::Off => "off",
        }
    }

    pub fn names(sources: &[Self]) -> String {
        sources
            .iter()
            .map(|motion| format!("\"{}\"", motion.name()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Override {
    pub controls: BTreeMap<String, Element>,
    pub motion: Option<Motion>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutEntry {
    pub system: String,
    pub nintendo: Nintendo,
    pub keep_keyboard: bool,
    pub motion: Option<Motion>,
    pub controls: BTreeMap<String, Element>,
    pub families: BTreeMap<String, Override>,
    pub games: BTreeMap<String, Override>,
}
