//! A pad family: the maker group a pad type belongs to.
//!
//! PlayStation, Xbox, Nintendo and Steam pads are a family each, whatever their model. A pad of
//! any other type, and a generic pad SDL knows nothing of, is a family of its own: the pads
//! `pads --fix --yes` may put in place of a missing one are those of the same family, and a
//! family of one model only ever finds that model again.
//!
//! A connected pad's family comes from the type SDL gives it, and a stored id's from its vendor,
//! as the id holds no type. So a third-party pad SDL types as a maker's (a Hori typed as a PS4 pad)
//! is in the maker's family while connected, and a stale binding of the maker's pad may be
//! pointed at it; its own stale binding, by its vendor, is a family of its own and is pointed only
//! at that model again. Lopsided on purpose: re-pointing stays within what a stored id can say,
//! and a binding it cannot place stays stale and is reported, never written wrongly. Knowing a
//! stored id's type would need SDL's table of pad types, which SDL3 does not expose.

use super::{ConnectedPad, PadType};

const SONY: u16 = 0x054c;
const MICROSOFT: u16 = 0x045e;
const NINTENDO: u16 = 0x057e;
const VALVE: u16 = 0x28de;

/// The maker group of a pad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Family {
    PlayStation,
    Xbox,
    Nintendo,
    Steam,
    /// Any other pad: named by its vendor and product when an id gave them, or by its name when
    /// the id gave only that. The key is lowercase.
    Other(String),
}

impl Family {
    /// The family the intent calls `name`: a maker (`playstation`, `xbox`, `nintendo`, `steam`)
    /// or a model by vendor and product (`054c:09cc`). `None` for any other name.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "playstation" => Some(Self::PlayStation),
            "xbox" => Some(Self::Xbox),
            "nintendo" => Some(Self::Nintendo),
            "steam" => Some(Self::Steam),
            other => crate::layout::family_problem(other)
                .is_none()
                .then(|| Self::Other(other.to_lowercase())),
        }
    }

    /// The family of a connected pad, from the type SDL gives it. A pad SDL types as a plain
    /// gamepad or not at all is a family of its own, by vendor and product.
    pub fn of_pad(pad: &ConnectedPad) -> Self {
        match pad.kind {
            PadType::Ps3 | PadType::Ps4 | PadType::Ps5 => Self::PlayStation,
            PadType::Xbox360 | PadType::XboxOne => Self::Xbox,
            PadType::SwitchPro
            | PadType::JoyConLeft
            | PadType::JoyConRight
            | PadType::JoyConPair
            | PadType::GameCube => Self::Nintendo,
            PadType::Steam => Self::Steam,
            PadType::Standard | PadType::Unknown => {
                Self::of_vendor_product(pad.vendor, pad.product)
            }
        }
    }

    /// The family a stored id names, by the vendor in it; the id holds no type. A vendor that is
    /// none of the four makers is a family with its product.
    pub fn of_vendor_product(vendor: u16, product: u16) -> Self {
        match vendor {
            SONY => Self::PlayStation,
            MICROSOFT => Self::Xbox,
            NINTENDO => Self::Nintendo,
            VALVE => Self::Steam,
            _ => Self::Other(format!("{vendor:04x}:{product:04x}")),
        }
    }

    /// The family a stored name names, for an emulator that keeps the pad's SDL name and nothing
    /// else of it. The name says its maker's pad, as SDL names it ("PS4 Controller", "Xbox Series
    /// X Controller").
    pub fn of_name(name: &str) -> Self {
        let lower = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
        if has(&["ps3", "ps4", "ps5", "dualshock", "dualsense", "playstation"]) {
            Self::PlayStation
        } else if has(&["xbox"]) {
            Self::Xbox
        } else if has(&["nintendo", "switch", "joy-con", "gamecube"]) {
            Self::Nintendo
        } else if has(&["steam"]) {
            Self::Steam
        } else {
            Self::Other(lower)
        }
    }

    /// Whether `pad` is in this family. A family of its own is found by the vendor and product or
    /// by the name it was made from, so an id that kept only a name still finds the pad.
    pub fn holds(&self, pad: &ConnectedPad) -> bool {
        match self {
            Self::Other(key) => {
                Self::of_pad(pad) == *self
                    || *key == pad.name.to_lowercase()
                    || *key == format!("{:04x}:{:04x}", pad.vendor, pad.product)
            }
            _ => Self::of_pad(pad) == *self || self.is_vendor_of(pad),
        }
    }

    /// Whether `pad` has the vendor of this maker, whatever type SDL gave it.
    fn is_vendor_of(&self, pad: &ConnectedPad) -> bool {
        *self == Self::of_vendor_product(pad.vendor, pad.product) && pad.vendor != 0
    }
}

#[cfg(test)]
mod tests;
