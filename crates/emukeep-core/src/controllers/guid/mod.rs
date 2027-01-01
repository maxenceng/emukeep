use std::fmt;

pub const BUS_USB: u16 = 0x03;
pub const BUS_BLUETOOTH: u16 = 0x05;
const BUS_VIRTUAL: u16 = 0xff;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidError {
    Length { found: usize },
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SdlGuid([u8; 16]);

impl SdlGuid {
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

    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn bytes(self) -> [u8; 16] {
        self.0
    }

    pub fn to_hex(self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn word(&self, index: usize) -> u16 {
        u16::from_le_bytes([self.0[index * 2], self.0[index * 2 + 1]])
    }

    fn is_standard(&self) -> bool {
        let bus = self.bus();
        (bus < 0x20 || bus == BUS_VIRTUAL) && self.word(3) == 0 && self.word(5) == 0
    }

    pub fn bus(&self) -> u16 {
        self.word(0)
    }

    pub fn vendor(&self) -> u16 {
        if self.is_standard() { self.word(2) } else { 0 }
    }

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
