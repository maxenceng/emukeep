//! What the controllers context hands the adapters to render: the pads in player order and, for
//! each player, the layout of each system as the player's pad gets it.

use std::collections::BTreeMap;

use super::{Element, Face, HotkeySet, Motion};

/// The letter SDL gives each face button of a pad, as the A, B, X or Y it counts as: SDL labels a
/// PlayStation pad's cross like an Xbox pad's A, and a Nintendo pad's east button A.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceLabels {
    pub south: Face,
    pub east: Face,
    pub west: Face,
    pub north: Face,
}

impl FaceLabels {
    /// The labels of an Xbox pad, which a PlayStation pad's shapes count as.
    pub const XBOX: Self = Self {
        south: Face::A,
        east: Face::B,
        west: Face::X,
        north: Face::Y,
    };

    /// The labels of a Nintendo pad, where the button on the right is A.
    pub const NINTENDO: Self = Self {
        south: Face::B,
        east: Face::A,
        west: Face::Y,
        north: Face::X,
    };

    /// The label of a face position, or `None` for an element that is not one.
    pub fn of(self, position: Element) -> Option<Face> {
        match position {
            Element::South => Some(self.south),
            Element::East => Some(self.east),
            Element::West => Some(self.west),
            Element::North => Some(self.north),
            _ => None,
        }
    }

    /// The position labelled `face`.
    pub fn position_of(self, face: Face) -> Element {
        [Element::South, Element::East, Element::West, Element::North]
            .into_iter()
            .find(|position| self.of(*position) == Some(face))
            .unwrap_or(Element::South)
    }
}

/// One connected pad, as an adapter needs it to write the pad's id and its bindings: the pads of
/// an enumeration are listed in the order SDL listed them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedFacts {
    pub guid: [u8; 16],
    pub name: String,
    /// The position among the pads SDL listed, which PCSX2 and DuckStation bind by.
    pub order: usize,
    pub labels: Option<FaceLabels>,
    /// SDL's mapping of the pad, from which Eden's raw joystick indices are read.
    pub mapping: Option<String>,
}

/// The pads that serve one player: usually one, a left and a right Joy-Con together are two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerPad {
    /// Indexes into [`LayoutPlan::connected`].
    pub members: Vec<usize>,
    /// Whether it is the Deck's own pad.
    pub builtin: bool,
}

/// A layout with every control given its element: the system's defaults, then the intent's layout,
/// then the pad's family, then the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLayout {
    /// Control name → element. A control with no element is left unbound.
    pub controls: BTreeMap<String, Element>,
    /// Whether the player's keyboard and mouse bindings stay.
    pub keep_keyboard: bool,
    /// Where the emulated motion reads from. `None` leaves the emulator's motion as it is: the
    /// system has none, or the motion would read a pad that has no sensors.
    pub motion: Option<Motion>,
}

/// One system's layout for one player: the one every game gets, and each game that maps
/// differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPlan {
    pub global: ResolvedLayout,
    /// By native game id.
    pub games: BTreeMap<String, ResolvedLayout>,
}

/// One player, in the order the players are ordered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerPlan {
    /// From 0.
    pub slot: usize,
    /// `None` when no pad serves the player: none is connected or SDL3 could not list them.
    pub pad: Option<PlayerPad>,
    /// Whether the player is the Switch's handheld mode: player 1 on the Deck's own pad with the
    /// Switch undocked. Every other player is a Pro Controller.
    pub handheld: bool,
    /// By the name of the system.
    pub systems: BTreeMap<String, SystemPlan>,
}

/// What an adapter renders into the files of one install of one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPlan {
    /// Every connected pad, in the order SDL listed them. Empty when none is connected or SDL3
    /// could not list them.
    pub connected: Vec<ConnectedFacts>,
    /// The players, up to four. Never empty: with no pad connected there is one player without a
    /// pad, for the targets that bind by position.
    pub players: Vec<PlayerPlan>,
    /// The slots, from 0, that a player could have and no connected pad fills. Empty when no pad
    /// is connected or SDL3 could not list them, which says that no player is to be unplugged.
    /// It is of every system: adapters read it through `player_slot`, which keeps it to a system
    /// with a layout.
    pub absent: Vec<usize>,
    /// The hotkeys, when the intent has a `[hotkeys]` table.
    pub hotkeys: Option<HotkeySet>,
    /// Whether the Switch is docked, which the display profile says.
    pub docked: bool,
    /// What was found of the pads and the order that the run goes on despite.
    pub warnings: Vec<String>,
}
