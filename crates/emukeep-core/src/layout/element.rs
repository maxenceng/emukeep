//! SDL3 positional gamepad elements, by the names the intent uses.

/// A place on a pad, named as SDL3 names it and not by what is printed there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Element {
    South,
    East,
    West,
    North,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    L1,
    R1,
    L2,
    R2,
    L3,
    R3,
    Back,
    Start,
    Guide,
    Misc1,
    Paddle1,
    Paddle2,
    Paddle3,
    Paddle4,
    Touchpad,
    LeftStick,
    RightStick,
    LeftStickUp,
    LeftStickDown,
    LeftStickLeft,
    LeftStickRight,
    RightStickUp,
    RightStickDown,
    RightStickLeft,
    RightStickRight,
}

impl Element {
    /// Every element, in the order the intent's documentation lists them.
    pub const ALL: [Self; 33] = [
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::DpadUp,
        Self::DpadDown,
        Self::DpadLeft,
        Self::DpadRight,
        Self::L1,
        Self::R1,
        Self::L2,
        Self::R2,
        Self::L3,
        Self::R3,
        Self::Back,
        Self::Start,
        Self::Guide,
        Self::Misc1,
        Self::Paddle1,
        Self::Paddle2,
        Self::Paddle3,
        Self::Paddle4,
        Self::Touchpad,
        Self::LeftStick,
        Self::RightStick,
        Self::LeftStickUp,
        Self::LeftStickDown,
        Self::LeftStickLeft,
        Self::LeftStickRight,
        Self::RightStickUp,
        Self::RightStickDown,
        Self::RightStickLeft,
        Self::RightStickRight,
    ];

    /// The name the intent writes the element as.
    pub const fn name(self) -> &'static str {
        match self {
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::North => "north",
            Self::DpadUp => "dpad_up",
            Self::DpadDown => "dpad_down",
            Self::DpadLeft => "dpad_left",
            Self::DpadRight => "dpad_right",
            Self::L1 => "l1",
            Self::R1 => "r1",
            Self::L2 => "l2",
            Self::R2 => "r2",
            Self::L3 => "l3",
            Self::R3 => "r3",
            Self::Back => "back",
            Self::Start => "start",
            Self::Guide => "guide",
            Self::Misc1 => "misc1",
            Self::Paddle1 => "paddle1",
            Self::Paddle2 => "paddle2",
            Self::Paddle3 => "paddle3",
            Self::Paddle4 => "paddle4",
            Self::Touchpad => "touchpad",
            Self::LeftStick => "left_stick",
            Self::RightStick => "right_stick",
            Self::LeftStickUp => "left_stick_up",
            Self::LeftStickDown => "left_stick_down",
            Self::LeftStickLeft => "left_stick_left",
            Self::LeftStickRight => "left_stick_right",
            Self::RightStickUp => "right_stick_up",
            Self::RightStickDown => "right_stick_down",
            Self::RightStickLeft => "right_stick_left",
            Self::RightStickRight => "right_stick_right",
        }
    }

    /// The element the intent calls `name`.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|element| element.name() == name)
    }

    /// Whether the element is a whole analog stick, which a stick control takes, and not a
    /// button, which every other control takes.
    pub const fn is_stick(self) -> bool {
        matches!(self, Self::LeftStick | Self::RightStick)
    }

    /// The name of every element, for a message that lists them.
    pub fn names() -> String {
        Self::ALL
            .iter()
            .map(|element| element.name())
            .collect::<Vec<_>>()
            .join(", ")
    }
}
