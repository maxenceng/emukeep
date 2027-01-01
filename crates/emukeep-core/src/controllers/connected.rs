use super::{Hardware, PhysicalPad, SdlGuid, Unidentifiable};
use crate::layout::FaceLabels;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadType {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedPad {
    pub order: usize,
    pub guid: SdlGuid,
    pub vendor: u16,
    pub product: u16,
    pub serial: Option<String>,
    pub name: String,
    pub kind: PadType,
    pub details: PadDetails,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PadDetails {
    pub player_index: Option<u32>,
    pub mapping: Option<String>,
    pub labels: Option<FaceLabels>,
    pub sensors: Option<bool>,
}

impl ConnectedPad {
    pub fn physical(&self, hardware: &Hardware) -> Result<PhysicalPad, Unidentifiable> {
        PhysicalPad::new(self.vendor, self.product, self.serial.as_deref(), hardware)
    }
}
