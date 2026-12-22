//! An SDL GUID, as a binding or SDL itself writes it.
//!
//! SDL lays a joystick's GUID out as sixteen bytes (`SDL_GetJoystickGUIDInfo`): a 16-bit bus, a
//! 16-bit CRC of the name, the vendor, a zero, the product, a zero, the version, and a driver
//! letter and a driver byte; all little-endian. A device SDL knows no vendor of gets the name
//! in the bytes after the CRC instead, which names no vendor and no product.

use std::fmt;

/// The bus of a USB device.
pub const BUS_USB: u16 = 0x03;
/// The bus of a Bluetooth device.
pub const BUS_BLUETOOTH: u16 = 0x05;
/// The bus SDL gives a virtual joystick (`SDL_HARDWARE_BUS_VIRTUAL`).
const BUS_VIRTUAL: u16 = 0xff;

/// Why text is not an SDL GUID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidError {
    /// A GUID is 32 hexadecimal digits; this has `found` characters.
    Length { found: usize },
    /// The text holds a character that is not a hexadecimal digit.
    NotHex,
}

impl fmt::Display for GuidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length { found } => {
                write!(f, "an SDL GUID is 32 hexadecimal digits, this has {found}")
            }
            Self::NotHex => f.write_str("an SDL GUID holds only hexadecimal digits"),
        }
    }
}

impl std::error::Error for GuidError {}

/// A 16-byte SDL joystick GUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SdlGuid([u8; 16]);

impl SdlGuid {
    /// The GUID of 32 hexadecimal digits, in either case.
    pub fn parse(text: &str) -> Result<Self, GuidError> {
        if text.len() != 32 {
            return Err(GuidError::Length {
                found: text.chars().count(),
            });
        }
        let mut bytes = [0u8; 16];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let digit = |c: u8| (c as char).to_digit(16).ok_or(GuidError::NotHex);
            *byte = u8::try_from(digit(pair[0])? * 16 + digit(pair[1])?)
                .map_err(|_| GuidError::NotHex)?;
        }
        Ok(Self(bytes))
    }

    /// The GUID of these bytes, as SDL hands them over.
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The 16 bytes of the GUID.
    pub fn bytes(self) -> [u8; 16] {
        self.0
    }

    /// The text SDL writes: 32 lowercase hexadecimal digits.
    pub fn to_hex(self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn word(&self, index: usize) -> u16 {
        u16::from_le_bytes([self.0[index * 2], self.0[index * 2 + 1]])
    }

    /// Whether the GUID is in the standard layout, which holds a vendor and a product.
    fn is_standard(&self) -> bool {
        let bus = self.bus();
        (bus < 0x20 || bus == BUS_VIRTUAL) && self.word(3) == 0 && self.word(5) == 0
    }

    /// The bus the device is on: [`BUS_USB`], [`BUS_BLUETOOTH`] and others. A connection detail.
    pub fn bus(&self) -> u16 {
        self.word(0)
    }

    /// The vendor, or 0 for a GUID that holds none (a name-only one).
    pub fn vendor(&self) -> u16 {
        if self.is_standard() { self.word(2) } else { 0 }
    }

    /// The product, or 0 for a GUID that holds none.
    pub fn product(&self) -> u16 {
        if self.is_standard() { self.word(4) } else { 0 }
    }
}

impl fmt::Display for SdlGuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[cfg(test)]
mod tests;
