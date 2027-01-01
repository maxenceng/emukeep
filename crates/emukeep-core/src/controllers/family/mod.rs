use super::{ConnectedPad, PadType};

const SONY: u16 = 0x054c;
const MICROSOFT: u16 = 0x045e;
const NINTENDO: u16 = 0x057e;
const VALVE: u16 = 0x28de;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Family {
    PlayStation,
    Xbox,
    Nintendo,
    Steam,
    Other(String),
}

impl Family {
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

    pub fn of_vendor_product(vendor: u16, product: u16) -> Self {
        match vendor {
            SONY => Self::PlayStation,
            MICROSOFT => Self::Xbox,
            NINTENDO => Self::Nintendo,
            VALVE => Self::Steam,
            _ => Self::Other(format!("{vendor:04x}:{product:04x}")),
        }
    }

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

    fn is_vendor_of(&self, pad: &ConnectedPad) -> bool {
        *self == Self::of_vendor_product(pad.vendor, pad.product) && pad.vendor != 0
    }
}

#[cfg(test)]
mod tests;
