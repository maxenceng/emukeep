//! A Redump disc key (`.dkey`): the 16 bytes of the key, or the same written as 32 hex digits, as
//! Redump hands them out. PS3Dec is given it as 32 hex digits.

use std::path::Path;

/// The key in the file at `path`, as 32 uppercase hex digits; why there is none.
pub(super) fn read(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("it cannot be read: {err}"))?;
    if bytes.len() == 16 {
        return Ok(bytes.iter().map(|b| format!("{b:02X}")).collect());
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim();
    if text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(text.to_ascii_uppercase());
    }
    Err(format!(
        "it is not a disc key: neither 16 bytes nor 32 hex digits ({} bytes)",
        bytes.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(bytes: &[u8]) -> Result<String, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Game.dkey");
        std::fs::write(&path, bytes).unwrap();
        read(&path)
    }

    #[test]
    fn sixteen_bytes_are_the_key_written_in_hex() {
        let bytes: Vec<u8> = (0..16).collect();

        assert_eq!(key(&bytes).unwrap(), "000102030405060708090A0B0C0D0E0F");
    }

    #[test]
    fn thirty_two_hex_digits_with_a_line_end_are_the_key_in_uppercase() {
        assert_eq!(
            key(b"00112233445566778899aabbccddeeff\r\n").unwrap(),
            "00112233445566778899AABBCCDDEEFF"
        );
    }

    #[test]
    fn anything_else_is_refused_with_its_size() {
        for bytes in [
            &b""[..],
            b"0011",
            &[0u8; 17],
            b"00112233445566778899aabbccddeefg",
        ] {
            let why = key(bytes).unwrap_err();
            assert!(why.contains("16 bytes nor 32 hex digits"), "{why}");
        }
    }
}
