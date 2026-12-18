//! Eden's native id: the base title id, sixteen upper-case hex digits ending in `000`
//! (`01007300020FA000`), which names `custom/<TITLEID>.ini` and the game's `load/<TITLEID>`
//! folder. An update (`...800`) and a DLC id name content of a game, not the game: Eden reads no
//! file of that name.

/// Whether `id` is a base title id. Anything else is refused with the reason, which names `id`.
pub(super) fn check(id: &str) -> Result<(), String> {
    let refuse = |reason: &str| {
        Err(format!(
            "`{id}` {reason}: Eden's native id is the base title id, sixteen upper-case hex digits ending in 000, such as 01007300020FA000"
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
    match &id[13..] {
        "000" => Ok(()),
        "800" => refuse("is an update id"),
        _ => refuse("is a DLC id"),
    }
}

/// The title id as the decimal number `[DisabledAddOns]` keys a game by. `id` is a base id.
pub(super) fn decimal(id: &str) -> Option<u64> {
    check(id).ok()?;
    u64::from_str_radix(id, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_title_id_is_sixteen_upper_case_hex_digits_ending_in_000() {
        for id in ["01007300020FA000", "0100000000010000", "0100ABCDEF012000"] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn a_lower_case_id_a_wrong_length_an_update_and_a_dlc_are_each_refused_with_the_reason() {
        let reason = |id| check(id).expect_err(id);
        assert!(reason("01007300020fa000").contains("lower-case"));
        assert!(reason("01007300020FA00").contains("sixteen digits"));
        assert!(reason("01007300020FA0000").contains("sixteen digits"));
        assert!(reason("").contains("sixteen digits"));
        assert!(reason("01007300020FA800").contains("update id"));
        assert!(reason("01007300020FB001").contains("DLC id"));
        assert!(reason("01007300020FA7FF").contains("DLC id"));
        for id in ["0100730002GFA000", "../01007300020FA", "01007300020FA00!"] {
            assert!(reason(id).contains("not a title id"), "{id}");
            assert!(reason(id).contains(&format!("`{id}`")));
        }
    }

    #[test]
    fn the_decimal_is_what_disabled_add_ons_key_a_game_by() {
        assert_eq!(decimal("0100000000010000"), Some(72_057_594_037_993_472));
        assert_eq!(decimal("01007300020FA800"), None);
    }
}
