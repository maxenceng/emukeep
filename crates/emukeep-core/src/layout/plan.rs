use std::collections::BTreeMap;

use super::{Element, Face, HotkeySet, Motion};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceLabels {
    pub south: Face,
    pub east: Face,
    pub west: Face,
    pub north: Face,
}

impl FaceLabels {
    pub const XBOX: Self = Self {
        south: Face::A,
        east: Face::B,
        west: Face::X,
        north: Face::Y,
    };

    pub const NINTENDO: Self = Self {
        south: Face::B,
        east: Face::A,
        west: Face::Y,
        north: Face::X,
    };

    pub fn of(self, position: Element) -> Option<Face> {
        match position {
            Element::South => Some(self.south),
            Element::East => Some(self.east),
            Element::West => Some(self.west),
            Element::North => Some(self.north),
            _ => None,
        }
    }

    pub fn position_of(self, face: Face) -> Element {
        [Element::South, Element::East, Element::West, Element::North]
            .into_iter()
            .find(|position| self.of(*position) == Some(face))
            .unwrap_or(Element::South)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedFacts {
    pub guid: [u8; 16],
    pub name: String,
    pub order: usize,
    pub labels: Option<FaceLabels>,
    pub mapping: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerPad {
    pub members: Vec<usize>,
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLayout {
    pub controls: BTreeMap<String, Element>,
    pub keep_keyboard: bool,
    pub motion: Option<Motion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPlan {
    pub global: ResolvedLayout,
    pub games: BTreeMap<String, ResolvedLayout>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerPlan {
    pub slot: usize,
    pub pad: Option<PlayerPad>,
    pub handheld: bool,
    pub systems: BTreeMap<String, SystemPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPlan {
    pub connected: Vec<ConnectedFacts>,
    pub players: Vec<PlayerPlan>,
    pub absent: Vec<usize>,
    pub hotkeys: Option<HotkeySet>,
    pub docked: bool,
    pub warnings: Vec<String>,
}
