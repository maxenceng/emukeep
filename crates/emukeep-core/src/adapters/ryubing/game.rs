//! Ryubing's native id: the base title id, sixteen lower-case hex digits ending in `000`
//! (`01007300020fa000`), which names `games/<title id>/Config.json` and
//! `mods/contents/<title id>` (`Program.GetDirGameUserConfig` takes `IdBaseString`, `ModLoader`
//! finds the folder by `x16`). An update (`...800`) and a DLC id name content of a game, not the
//! game: Ryubing reads no file of that name.

/// Whether `id` is a base title id. Anything else is refused with the reason, which names `id`.
pub(super) fn check(id: &str) -> Result<(), String> {
    let refuse = |reason: &str| {
        Err(format!(
            "`{id}` {reason}: Ryubing's native id is the base title id, sixteen lower-case hex digits ending in 000, such as 01007300020fa000"
        ))
    };
    let lower_hex = |text: &str| {
        text.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if id.len() != 16 {
        return refuse("is not sixteen digits long");
    }
    if id.bytes().all(|b| b.is_ascii_hexdigit()) && !lower_hex(id) {
        return refuse("has upper-case digits");
    }
    if !lower_hex(id) {
        return refuse("is not a title id");
    }
    match &id[13..] {
        "000" => Ok(()),
        "800" => refuse("is an update id"),
        _ => refuse("is a DLC id"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_title_id_is_sixteen_lower_case_hex_digits_ending_in_000() {
        for id in ["01007300020fa000", "0100000000010000", "0100abcdef012000"] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn an_upper_case_id_a_wrong_length_an_update_and_a_dlc_are_each_refused_with_the_reason() {
        let reason = |id| check(id).expect_err(id);
        assert!(reason("01007300020FA000").contains("upper-case"));
        assert!(reason("01007300020fa00").contains("sixteen digits"));
        assert!(reason("01007300020fa0000").contains("sixteen digits"));
        assert!(reason("").contains("sixteen digits"));
        assert!(reason("01007300020fa800").contains("update id"));
        assert!(reason("01007300020fb001").contains("DLC id"));
        assert!(reason("01007300020fa7ff").contains("DLC id"));
        for id in ["0100730002gfa000", "../01007300020fa", "01007300020fa00!"] {
            assert!(reason(id).contains("not a title id"), "{id}");
            assert!(reason(id).contains(&format!("`{id}`")));
        }
    }
}
