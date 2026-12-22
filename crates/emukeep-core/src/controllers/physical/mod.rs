//! A physical pad, and when two ids are the same one.
//!
//! A pad is identified by its vendor and product, and by its serial when both sides have one
//! (a DS4 or DualSense over HIDAPI reports its MAC). The bus, the driver and version bytes and
//! the CRC of an SDL GUID are details of one connection and are not part of it.
//!
//! The same-pad rule is [`PhysicalPad::is_same_pad`] and not `==`, because it is not transitive:
//! a pad with no serial is the same pad as every pad of its vendor and product, whose serials
//! differ from each other. That is why a binding, whose GUID carries no serial, names every
//! connected pad of its kind. With no `PartialEq`, no `dedup` or `contains` can lean on it.

use std::fmt;

use super::SdlGuid;
use crate::adapters::Host;

/// Nintendo's vendor id, which the Joy-Cons have.
const NINTENDO: u16 = 0x057e;
const JOY_CON_LEFT: u16 = 0x2006;
const JOY_CON_RIGHT: u16 = 0x2007;
/// What SDL gives a left and right Joy-Con it combines into one device.
const JOY_CON_PAIR: u16 = 0x2008;

const VALVE: u16 = 0x28de;
/// The Steam Deck's built-in pad.
const DECK_BUILT_IN: u16 = 0x1205;
/// Steam Input's virtual pad.
const STEAM_VIRTUAL: u16 = 0x11ff;

/// What the machine is, where it changes which pads are the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hardware {
    steam_deck: bool,
}

impl Hardware {
    /// Any machine that is not a Steam Deck.
    pub const fn other() -> Self {
        Self { steam_deck: false }
    }

    pub const fn steam_deck() -> Self {
        Self { steam_deck: true }
    }

    /// The machine `host` describes.
    pub fn of(host: &Host) -> Self {
        Self {
            steam_deck: host.is_steam_deck(),
        }
    }

    pub const fn is_steam_deck(self) -> bool {
        self.steam_deck
    }
}

/// An id that is the same pad as nothing: it names no vendor, only a name.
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
    /// A left and a right Joy-Con used as one pad, by the serial of each when known.
    JoyConPair {
        left: Option<String>,
        right: Option<String>,
    },
}

/// A controller as the person holding it would name it.
#[derive(Debug, Clone)]
pub struct PhysicalPad {
    identity: Identity,
}

impl PhysicalPad {
    /// The pad of this vendor and product, with its serial when SDL reports one. On a Steam Deck
    /// Steam's virtual pad is the built-in one.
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

    /// The pad a binding's GUID names: it carries no serial.
    pub fn from_guid(guid: &SdlGuid, hardware: &Hardware) -> Result<Self, Unidentifiable> {
        Self::new(guid.vendor(), guid.product(), None, hardware)
    }

    /// A left and a right Joy-Con used together, by the serial of each when SDL reports one.
    pub fn joy_con_pair(left: Option<&str>, right: Option<&str>) -> Self {
        Self {
            identity: Identity::JoyConPair {
                left: left.map(str::to_owned),
                right: right.map(str::to_owned),
            },
        }
    }

    /// Whether this is a left Joy-Con, which pairs with a right one.
    pub(super) fn is_left_joy_con(vendor: u16, product: u16) -> bool {
        vendor == NINTENDO && product == JOY_CON_LEFT
    }

    /// Whether this is a right Joy-Con.
    pub(super) fn is_right_joy_con(vendor: u16, product: u16) -> bool {
        vendor == NINTENDO && product == JOY_CON_RIGHT
    }

    /// The vendor, product and serial of a single pad; `None` for a pair of Joy-Cons.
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

/// Serials that are both there must match; one missing matches anything.
fn serials_agree(one: &Option<String>, other: &Option<String>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one == other,
        _ => true,
    }
}

impl PhysicalPad {
    /// Whether `self` and `other` are the same physical pad: the same vendor and product, and the
    /// same serial when both have one; for a pair of Joy-Cons, the same serial of each side that
    /// both know. On a Steam Deck the virtual pad was made the built-in one at construction.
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
