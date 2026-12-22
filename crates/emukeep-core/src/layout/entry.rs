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

/// The layout the intent gives one system: what it changes of the shipped defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutEntry {
    pub system: String,
    pub nintendo: Nintendo,
    pub keep_keyboard: bool,
    /// Control → element.
    pub controls: BTreeMap<String, Element>,
    /// Family name → the controls it maps differently.
    pub families: BTreeMap<String, BTreeMap<String, Element>>,
    /// Native game id → the controls it maps differently.
    pub games: BTreeMap<String, BTreeMap<String, Element>>,
}
