//! Cemu's native id: the base title id in sixteen lower-case hex digits (`00050000101c9500`),
//! which names the game's `gameProfiles/<title id>.ini` (`GameProfile::Load` formats it `{:016x}`).
//! An update (`0005000e...`) and a DLC id (`0005000c...`) name content of a game, not the game:
//! Cemu reads no profile of that name, and a game's update and DLC use the profile of its base.

/// The title types of the high word of an id that are not a game's own: Cemu's installed updates
/// and add-on content.
const UPDATE: &str = "0005000e";
const DLC: &str = "0005000c";

/// Whether `id` is a base title id. Anything else is refused with the reason, which names `id`.
pub(super) fn check(id: &str) -> Result<(), String> {
    let refuse = |reason: &str| {
        Err(format!(
            "`{id}` {reason}: Cemu names a game's profile after its base title id, sixteen lower-case hex digits, such as 00050000101c9500"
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
    fn a_base_title_id_is_sixteen_lower_case_hex_digits() {
        for id in ["00050000101c9500", "00050002101c9500", "0005001010004000"] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn an_upper_case_id_a_wrong_length_an_update_and_a_dlc_are_each_refused_with_the_reason() {
        let reason = |id| check(id).expect_err(id);
        assert!(reason("00050000101C9500").contains("upper-case"));
        assert!(reason("00050000101c950").contains("sixteen digits"));
        assert!(reason("00050000101c95000").contains("sixteen digits"));
        assert!(reason("").contains("sixteen digits"));
        assert!(reason("0005000e101c9500").contains("update id"));
        assert!(reason("0005000c101c9500").contains("DLC id"));
        for id in ["00050000101c950g", "../0005000010c95", "00050000101c950!"] {
            assert!(reason(id).contains("not a title id"), "{id}");
            assert!(reason(id).contains(&format!("`{id}`")));
        }
    }

    #[test]
    fn a_mixed_case_id_is_refused_as_upper_case() {
        assert!(
            check("00050000101c950A")
                .expect_err("mixed")
                .contains("upper-case")
        );
    }
}
