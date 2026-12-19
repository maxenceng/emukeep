//! Azahar's native id: the title id, sixteen upper-case hex digits (`0004000000033500`), which
//! names `custom/<TITLEID>.ini`, `cheats/<TITLEID>.txt`, `load/mods/<TITLEID>` and
//! `load/textures/<TITLEID>`. Azahar names them with `{:016X}` of the id its loader reads from the
//! application (`citra_qt.cpp`). An update (`0004000E...`) and a DLC id (`0004008C...`) name
//! content of an application, not the application: Azahar reads no file of that name.

/// The high half of an update's title id.
const UPDATE: &str = "0004000E";

/// The high half of a DLC's title id.
const DLC: &str = "0004008C";

/// Whether `id` is an application's title id. Anything else is refused with the reason, which
/// names `id`.
pub(super) fn check(id: &str) -> Result<(), String> {
    let refuse = |reason: &str| {
        Err(format!(
            "`{id}` {reason}: Azahar's native id is the title id, sixteen upper-case hex digits, such as 0004000000033500"
        ))
    };
    let upper_hex = |text: &str| {
        text.bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    };
    if id.len() != 16 {
        return refuse("is not sixteen digits long");
    }
    if id.bytes().all(|b| b.is_ascii_hexdigit()) && !upper_hex(id) {
        return refuse("has lower-case digits");
    }
    if !upper_hex(id) {
        return refuse("is not a title id");
    }
    match &id[..8] {
        UPDATE => refuse("is an update id"),
        DLC => refuse("is a DLC id"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_id_is_sixteen_upper_case_hex_digits() {
        for id in ["0004000000033500", "00040000001B5000", "0004001000021000"] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn a_lower_case_id_a_wrong_length_an_update_and_a_dlc_are_each_refused_with_the_reason() {
        let reason = |id| check(id).expect_err(id);
        assert!(reason("00040000001b5000").contains("lower-case"));
        assert!(reason("00040000001B500").contains("sixteen digits"));
        assert!(reason("00040000001B50000").contains("sixteen digits"));
        assert!(reason("").contains("sixteen digits"));
        assert!(reason("0004000E00033500").contains("update id"));
        assert!(reason("0004008C00033500").contains("DLC id"));
        for id in ["0004000G00033500", "../0004000000033", "000400000003350!"] {
            assert!(reason(id).contains("not a title id"), "{id}");
            assert!(reason(id).contains(&format!("`{id}`")));
        }
    }
}
