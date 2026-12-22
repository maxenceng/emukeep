//! One pad SDL3 enumerates.

use super::{Hardware, PhysicalPad, SdlGuid, Unidentifiable};
use crate::layout::FaceLabels;

/// The kind of pad SDL3 says a joystick is.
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
    pub details: PadDetails,
}

/// What SDL3 says of a pad beyond who it is, which layouts need.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PadDetails {
    /// The player index SDL gives the pad: under Steam, the Steam Input slot.
    pub player_index: Option<u32>,
    /// SDL's mapping of the pad, the string that says which joystick button, hat or axis each
    /// gamepad element is.
    pub mapping: Option<String>,
    /// The letters SDL prints on the pad's face buttons.
    pub labels: Option<FaceLabels>,
    /// Whether SDL reads a gyro or an accelerometer on the pad; `None` when it could not say, as
    /// for a pad it could not open or a cache written before it was asked.
    pub sensors: Option<bool>,
}

impl ConnectedPad {
    /// The physical pad this is, or why it is none: SDL gave it no vendor.
    pub fn physical(&self, hardware: &Hardware) -> Result<PhysicalPad, Unidentifiable> {
        PhysicalPad::new(self.vendor, self.product, self.serial.as_deref(), hardware)
    }
}
