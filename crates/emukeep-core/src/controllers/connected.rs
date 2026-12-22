//! One pad SDL3 enumerates.

use super::{Hardware, PhysicalPad, SdlGuid, Unidentifiable};

/// The kind of pad SDL3 says a joystick is (`SDL_GamepadType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadType {
    /// SDL does not know, or the joystick is not a gamepad.
    Unknown,
    Standard,
    Xbox360,
    XboxOne,
    Ps3,
    Ps4,
    Ps5,
    SwitchPro,
    JoyConLeft,
    JoyConRight,
    JoyConPair,
    GameCube,
    Steam,
}

impl PadType {
    /// The type for SDL's `SDL_GamepadType` number; a number SDL3 does not have yet is `Unknown`.
    pub fn from_sdl(number: i32) -> Self {
        match number {
            1 => Self::Standard,
            2 => Self::Xbox360,
            3 => Self::XboxOne,
            4 => Self::Ps3,
            5 => Self::Ps4,
            6 => Self::Ps5,
            7 => Self::SwitchPro,
            8 => Self::JoyConLeft,
            9 => Self::JoyConRight,
            10 => Self::JoyConPair,
            11 => Self::GameCube,
            12 => Self::Steam,
            _ => Self::Unknown,
        }
    }

    /// A stable name, as the cache and `--json` write it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Standard => "standard",
            Self::Xbox360 => "xbox360",
            Self::XboxOne => "xboxone",
            Self::Ps3 => "ps3",
            Self::Ps4 => "ps4",
            Self::Ps5 => "ps5",
            Self::SwitchPro => "switch-pro",
            Self::JoyConLeft => "joycon-left",
            Self::JoyConRight => "joycon-right",
            Self::JoyConPair => "joycon-pair",
            Self::GameCube => "gamecube",
            Self::Steam => "steam",
        }
    }

    /// The type with this [`id`](Self::id), if there is one.
    pub fn from_id(id: &str) -> Option<Self> {
        [
            Self::Unknown,
            Self::Standard,
            Self::Xbox360,
            Self::XboxOne,
            Self::Ps3,
            Self::Ps4,
            Self::Ps5,
            Self::SwitchPro,
            Self::JoyConLeft,
            Self::JoyConRight,
            Self::JoyConPair,
            Self::GameCube,
            Self::Steam,
        ]
        .into_iter()
        .find(|kind| kind.id() == id)
    }
}

/// A pad SDL3 enumerates now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedPad {
    /// Where SDL listed it: 0 is the first.
    pub order: usize,
    pub guid: SdlGuid,
    pub vendor: u16,
    pub product: u16,
    /// What SDL reports as the pad's serial, when it does.
    pub serial: Option<String>,
    pub name: String,
    pub kind: PadType,
}

impl ConnectedPad {
    /// The physical pad this is, or why it is none: SDL gave it no vendor.
    pub fn physical(&self, hardware: &Hardware) -> Result<PhysicalPad, Unidentifiable> {
        PhysicalPad::new(self.vendor, self.product, self.serial.as_deref(), hardware)
    }
}
