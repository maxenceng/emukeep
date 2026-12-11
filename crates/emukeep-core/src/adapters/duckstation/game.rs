//! DuckStation's native id: the game's serial (`SLUS-00594`), which names its
//! `gamesettings/<SERIAL>.ini` and its `.cht` files. DuckStation also names a game it has no
//! serial for `HASH-<hash>` or `LSP-<hash>`; those are not accepted.

/// Whether `id` is a serial: four upper-case letters, a dash and five digits. Anything else is
/// refused with the reason, which names `id`.
pub(super) fn check(id: &str) -> Result<(), String> {
    if is_serial(id) {
        return Ok(());
    }
    Err(if id.starts_with("HASH-") || id.starts_with("LSP-") {
        format!(
            "`{id}` is a game DuckStation has no serial for: its native id is a serial such as SLUS-00594, and a game without one is not handled"
        )
    } else {
        format!(
            "`{id}` is not a serial: DuckStation's native id is four upper-case letters, a dash and five digits, such as SLUS-00594"
        )
    })
}

/// A serial as the game database writes the ones of PlayStation discs.
pub(super) fn is_serial(text: &str) -> bool {
    matches!(
        text.split_once('-'),
        Some((letters, digits))
            if letters.len() == 4
                && letters.bytes().all(|b| b.is_ascii_uppercase())
                && digits.len() == 5
                && digits.bytes().all(|b| b.is_ascii_digit())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_serial_is_four_upper_case_letters_a_dash_and_five_digits() {
        for id in ["SLUS-00594", "SCES-02153", "PAPX-90001", "SLPM-86355"] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn anything_else_is_refused_naming_the_id() {
        for id in [
            "",
            "SLUS00594",
            "slus-00594",
            "Slus-00594",
            "SLUS-0059",
            "SLUS-005940",
            "SLU-00594",
            "SLUSA-00594",
            "SLUS-0059A",
            "SLUS-00594-1",
            "SLUS-00594_1",
            "SLUS-00594.ini",
            "../SLUS-00594",
            "SLUS-\u{660}0594",
        ] {
            let reason = check(id).expect_err(id);
            assert!(
                reason.contains(&format!("`{id}` is not a serial")),
                "{id}: {reason}"
            );
        }
    }

    #[test]
    fn a_hash_or_launch_path_name_is_refused_as_a_game_without_a_serial() {
        for id in [
            "HASH-0123456789ABCDEF",
            "LSP-0123456789ABCDEF",
            "HASH-",
            "LSP-1",
        ] {
            let reason = check(id).expect_err(id);
            assert!(reason.contains("has no serial for"), "{id}: {reason}");
        }
    }
}
