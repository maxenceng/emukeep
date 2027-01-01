use std::collections::BTreeMap;

use super::Element;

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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HotkeySet {
    combos: BTreeMap<Hotkey, Vec<Element>>,
}

impl HotkeySet {
    pub fn new(combos: BTreeMap<Hotkey, Vec<Element>>) -> Self {
        Self { combos }
    }

    pub fn combo(&self, hotkey: Hotkey) -> Option<&[Element]> {
        self.combos.get(&hotkey).map(Vec::as_slice)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Hotkey, &[Element])> {
        self.combos
            .iter()
            .map(|(hotkey, combo)| (*hotkey, combo.as_slice()))
    }
}
