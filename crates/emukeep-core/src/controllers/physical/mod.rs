use std::fmt;

use super::SdlGuid;
use crate::adapters::Host;

const NINTENDO: u16 = 0x057e;
const JOY_CON_LEFT: u16 = 0x2006;
const JOY_CON_RIGHT: u16 = 0x2007;
const JOY_CON_PAIR: u16 = 0x2008;

const VALVE: u16 = 0x28de;
const DECK_BUILT_IN: u16 = 0x1205;
const STEAM_VIRTUAL: u16 = 0x11ff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hardware {
    steam_deck: bool,
}

impl Hardware {
    pub const fn other() -> Self {
        Self { steam_deck: false }
    }

    pub const fn steam_deck() -> Self {
        Self { steam_deck: true }
    }

    pub fn of(host: &Host) -> Self {
        Self {
            steam_deck: host.is_steam_deck(),
        }
    }

    pub const fn is_steam_deck(self) -> bool {
        self.steam_deck
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unidentifiable;

impl fmt::Display for Unidentifiable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the id names no vendor, only the pad's name, so it is the same pad as no pad")
    }
}

impl std::error::Error for Unidentifiable {}

#[derive(Debug, Clone)]
enum Identity {
    Pad {
        vendor: u16,
        product: u16,
        serial: Option<String>,
    },
    JoyConPair {
        left: Option<String>,
        right: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct PhysicalPad {
    identity: Identity,
}

impl PhysicalPad {
    pub fn new(
        vendor: u16,
        product: u16,
        serial: Option<&str>,
        hardware: &Hardware,
    ) -> Result<Self, Unidentifiable> {
        if vendor == 0 {
            return Err(Unidentifiable);
        }
        if vendor == NINTENDO && product == JOY_CON_PAIR {
            return Ok(Self::joy_con_pair(None, None));
        }
        let product = if hardware.steam_deck && vendor == VALVE && product == STEAM_VIRTUAL {
            DECK_BUILT_IN
        } else {
            product
        };
        Ok(Self {
            identity: Identity::Pad {
                vendor,
                product,
                serial: serial.map(str::to_owned),
            },
        })
    }

    pub fn from_guid(guid: &SdlGuid, hardware: &Hardware) -> Result<Self, Unidentifiable> {
        Self::new(guid.vendor(), guid.product(), None, hardware)
    }

    pub fn joy_con_pair(left: Option<&str>, right: Option<&str>) -> Self {
        Self {
            identity: Identity::JoyConPair {
                left: left.map(str::to_owned),
                right: right.map(str::to_owned),
            },
        }
    }

    pub(super) fn is_left_joy_con(vendor: u16, product: u16) -> bool {
        vendor == NINTENDO && product == JOY_CON_LEFT
    }

    pub(super) fn is_right_joy_con(vendor: u16, product: u16) -> bool {
        vendor == NINTENDO && product == JOY_CON_RIGHT
    }

    pub fn single(&self) -> Option<(u16, u16, Option<&str>)> {
        match &self.identity {
            Identity::Pad {
                vendor,
                product,
                serial,
            } => Some((*vendor, *product, serial.as_deref())),
            Identity::JoyConPair { .. } => None,
        }
    }

    pub fn is_joy_con_pair(&self) -> bool {
        matches!(self.identity, Identity::JoyConPair { .. })
    }
}

fn serials_agree(one: &Option<String>, other: &Option<String>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one == other,
        _ => true,
    }
}

impl PhysicalPad {
    pub fn is_same_pad(&self, other: &Self) -> bool {
        match (&self.identity, &other.identity) {
            (
                Identity::Pad {
                    vendor,
                    product,
                    serial,
                },
                Identity::Pad {
                    vendor: other_vendor,
                    product: other_product,
                    serial: other_serial,
                },
            ) => {
                vendor == other_vendor
                    && product == other_product
                    && serials_agree(serial, other_serial)
            }
            (
                Identity::JoyConPair { left, right },
                Identity::JoyConPair {
                    left: other_left,
                    right: other_right,
                },
            ) => serials_agree(left, other_left) && serials_agree(right, other_right),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
