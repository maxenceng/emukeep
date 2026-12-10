//! How `QSettings` writes values in INI files: quoting, backslash escapes and `@Variant(...)`.

use crate::intent::Value;

use super::scalar;

/// The text a raw Qt value stands for: unquoted, unescaped, and a `@Variant` number as that
/// number. A variant that is not a number is returned as it was written.
pub(super) fn decode(raw: &str) -> String {
    if let Some(inner) = raw
        .strip_prefix("@Variant(")
        .and_then(|r| r.strip_suffix(')'))
    {
        return variant_number(&unescape_bytes(inner)).unwrap_or_else(|| raw.to_owned());
    }
    match raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) => String::from_utf8_lossy(&unescape_bytes(inner)).into_owned(),
        None => String::from_utf8_lossy(&unescape_bytes(raw)).into_owned(),
    }
}

/// Whether the raw value is written in quotes.
pub(super) fn is_quoted(raw: &str) -> bool {
    raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"')
}

/// A value as Qt reads it back as the same thing: a bare token, or quoted when a string needs it
/// (or `quoted` keeps the quotes the file already had).
pub(super) fn encode(value: &Value, quoted: bool) -> String {
    let text = scalar::render(value);
    let needs = match value {
        Value::String(s) => {
            s.starts_with(|c: char| c.is_whitespace() || c == '@')
                || s.ends_with(char::is_whitespace)
                || s.contains([',', '"', '\\', ';'])
                || s.chars().any(char::is_control)
        }
        _ => false,
    };
    if !(needs || quoted && matches!(value, Value::String(_))) {
        return text;
    }
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Undoes Qt's backslash escapes: `\0` is a NUL byte, `\xHH` a byte, `\\` a backslash.
fn unescape_bytes(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 == bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        match bytes[i] {
            b'0' => out.push(0),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'x' => {
                let digits = bytes[i + 1..]
                    .iter()
                    .take(2)
                    .take_while(|b| b.is_ascii_hexdigit())
                    .count();
                let hex = &text[i + 1..i + 1 + digits];
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) if digits > 0 => out.push(byte),
                    _ => out.push(b'x'),
                }
                i += digits;
            }
            other => out.push(other),
        }
        i += 1;
    }
    out
}

/// The number a serialised `QVariant` holds: a 4-byte type id, then the value big-endian.
fn variant_number(bytes: &[u8]) -> Option<String> {
    let (id, payload) = bytes.split_first_chunk::<4>()?;
    let id = u32::from_be_bytes(*id);
    match (id, payload.len()) {
        (1, 1) => Some((payload[0] != 0).to_string()),
        (2, 4) => Some(i32::from_be_bytes(payload.try_into().ok()?).to_string()),
        (6, 8) => Some(format!(
            "{:?}",
            f64::from_be_bytes(payload.try_into().ok()?)
        )),
        (_, 1 | 2 | 4 | 8) => {
            let n = payload
                .iter()
                .fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
            i64::try_from(n).ok().map(|n| n.to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_reads_as_the_number_it_holds() {
        assert_eq!(decode(r"@Variant(\0\0\0\x81\0\0\0\0\0\0\0\x64)"), "100");
        assert_eq!(decode(r"@Variant(\0\0\0\x84\0\0\0\0\0\0`q)"), "24689");
        assert_eq!(decode(r"@Variant(\0\0\0\x84\0\0\0\0\0\0\0\0)"), "0");
        assert_eq!(decode(r"@Variant(\0\0\0\x2\0\0\0\x7)"), "7");
    }

    #[test]
    fn a_variant_that_is_not_a_number_is_left_as_written() {
        let raw = r"@Variant(\0\0\0\n\0\0\0\x2\0a)";
        assert_eq!(decode(raw), raw);
    }

    #[test]
    fn quotes_and_escapes_are_removed() {
        assert_eq!(decode(r#""button:1,engine:sdl""#), "button:1,engine:sdl");
        assert_eq!(decode(r#""say \"hi\"""#), r#"say "hi""#);
        assert_eq!(decode(r"C:\\games"), r"C:\games");
    }

    #[test]
    fn strings_with_commas_are_quoted_and_the_rest_are_bare() {
        assert_eq!(encode(&Value::String("a,b".into()), false), r#""a,b""#);
        assert_eq!(encode(&Value::String("Auto".into()), false), "Auto");
        assert_eq!(encode(&Value::String("Auto".into()), true), r#""Auto""#);
        assert_eq!(encode(&Value::Integer(3), true), "3");
        assert_eq!(encode(&Value::String(r"a\b".into()), false), r#""a\\b""#);
    }
}
