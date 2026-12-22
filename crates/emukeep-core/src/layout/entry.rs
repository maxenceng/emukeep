//! One layout of the intent, as the contexts that resolve and render it read it.

use std::collections::BTreeMap;

use super::Element;

/// How the Nintendo face buttons of a system's defaults are placed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Nintendo {
    /// The emulated A is the button on the right, whatever is printed on the pad.
    #[default]
    Positions,
    /// The emulated A is the button the pad prints an A on.
    Labels,
}

/// The motion source: where the emulated pad's motion (its gyro and accelerometer) reads from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// The connected pad's own sensors, through SDL.
    Pad,
    /// A CemuHook (DSU) server: on a Deck, EmuDeck's `GyroDSU` serving the built-in gyro.
    Dsu,
    /// No motion: the emulator's own default when it has one that reads no sensor.
    Off,
}

impl Motion {
    pub const ALL: [Self; 3] = [Self::Pad, Self::Dsu, Self::Off];

    /// The source the intent calls `name`.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|motion| motion.name() == name)
    }

    /// The name the intent gives the source.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pad => "pad",
            Self::Dsu => "dsu",
            Self::Off => "off",
        }
    }

    /// `sources`' names, for a message that lists them.
    pub fn names(sources: &[Self]) -> String {
        sources
            .iter()
            .map(|motion| format!("\"{}\"", motion.name()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What a family or a game changes of a layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Override {
    /// Control → element.
    pub controls: BTreeMap<String, Element>,
    pub motion: Option<Motion>,
}

/// The layout the intent gives one system: what it changes of the shipped defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutEntry {
    pub system: String,
    pub nintendo: Nintendo,
    pub keep_keyboard: bool,
    /// The motion source, when the layout names one over the system's default.
    pub motion: Option<Motion>,
    /// Control → element.
    pub controls: BTreeMap<String, Element>,
    /// Family name → what it changes. A maker's family applies before a model's
    /// (`054c:09cc`), so the model's wins where both name a control.
    pub families: BTreeMap<String, Override>,
    /// Native game id → what it changes, over the family's.
    pub games: BTreeMap<String, Override>,
}
