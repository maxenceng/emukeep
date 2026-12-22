//! The fixed set of actions a controller combo can do while a game runs.

use std::collections::BTreeMap;

use super::Element;

/// An action of the hotkey set. Each emulator that has a controller hotkey for it is given the
/// combo; one that has none is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hotkey {
    Quit,
    Menu,
    SaveState,
    LoadState,
    NextSlot,
    PreviousSlot,
    FastForward,
}

impl Hotkey {
    pub const ALL: [Self; 7] = [
        Self::Quit,
        Self::Menu,
        Self::SaveState,
        Self::LoadState,
        Self::NextSlot,
        Self::PreviousSlot,
        Self::FastForward,
    ];

    /// The name the intent writes the action as.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Quit => "quit",
            Self::Menu => "menu",
            Self::SaveState => "save_state",
            Self::LoadState => "load_state",
            Self::NextSlot => "next_slot",
            Self::PreviousSlot => "previous_slot",
            Self::FastForward => "fast_forward",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|hotkey| hotkey.name() == name)
    }

    pub fn names() -> String {
        Self::ALL
            .iter()
            .map(|hotkey| hotkey.name())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The combo of each action, as the person holds it: the buttons, in the order they are pressed.
/// A set built from the intent holds every action.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HotkeySet {
    combos: BTreeMap<Hotkey, Vec<Element>>,
}

impl HotkeySet {
    pub fn new(combos: BTreeMap<Hotkey, Vec<Element>>) -> Self {
        Self { combos }
    }

    /// The combo of `hotkey`, or none when the set holds none for it.
    pub fn combo(&self, hotkey: Hotkey) -> Option<&[Element]> {
        self.combos.get(&hotkey).map(Vec::as_slice)
    }

    /// Every action with its combo, in the order of [`Hotkey::ALL`].
    pub fn iter(&self) -> impl Iterator<Item = (Hotkey, &[Element])> {
        self.combos
            .iter()
            .map(|(hotkey, combo)| (*hotkey, combo.as_slice()))
    }
}
