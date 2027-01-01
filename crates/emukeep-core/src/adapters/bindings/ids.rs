pub(crate) fn hex(guid: &[u8; 16]) -> String {
    guid.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn guid_from_hex(text: &str) -> Option<[u8; 16]> {
    if text.len() != 32 || !text.is_ascii() {
        return None;
    }
    let mut guid = [0u8; 16];
    for (byte, pair) in guid.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(guid)
}

pub(crate) fn zero_crc(mut guid: [u8; 16]) -> [u8; 16] {
    guid[2] = 0;
    guid[3] = 0;
    guid
}
