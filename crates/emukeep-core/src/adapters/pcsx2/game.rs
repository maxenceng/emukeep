//! PCSX2's native id: `<SERIAL>_<CRC>`, which names the game's `gamesettings/<SERIAL>_<CRC>.ini`
//! and its `.pnach` files. PCSX2 also reads a CRC alone (`<CRC>.ini`), for a game it has no
//! serial for; that form is not accepted.

/// Whether `id` is `<SERIAL>_<CRC>`. A serial alone, a CRC alone and anything else are refused
/// with the reason, which names `id`.
pub(super) fn check(id: &str) -> Result<(), String> {
    let refuse = |reason: &str| {
        Err(format!(
            "`{id}` {reason}: PCSX2's native id is <SERIAL>_<CRC>, such as SLUS-21269_28703748"
        ))
    };
    match id.split_once('_') {
        Some((serial, crc)) if is_serial(serial) && is_crc(crc) => Ok(()),
        Some((serial, _)) if !is_serial(serial) => refuse("does not start with a serial"),
        Some(_) => refuse("does not end with a CRC of 8 upper-case hex digits"),
        None if is_serial(id) => refuse("is a serial without its CRC"),
        None if is_crc(id) => refuse("is a CRC without its serial"),
        None => refuse("is not a game id"),
    }
}

/// A serial as the game database writes them: upper-case letters and digits, a dash between two
/// runs of them (`SLUS-21269`, `SLPS-25045P`, `DMP-P205`).
fn is_serial(text: &str) -> bool {
    let run = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    };
    matches!(text.split_once('-'), Some((head, tail)) if run(head) && run(tail))
}

/// PCSX2 writes the CRC as `{:08X}`: 8 digits, upper-case.
fn is_crc(text: &str) -> bool {
    text.len() == 8
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn a_serial_and_a_crc_of_eight_upper_case_hex_digits_are_accepted() {
        for id in [
            "SLUS-21269_28703748",
            "SCUS-97113_6F8545DB",
            "SLPS-25045P_0000ABCD",
            "DMP-P205_FFFFFFFF",
        ] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn a_serial_alone_and_a_crc_alone_are_refused_with_the_reason() {
        let reason = |id| check(id).expect_err(id);
        assert!(reason("SLUS-21269").contains("serial without its CRC"));
        assert!(reason("28703748").contains("CRC without its serial"));
        assert!(reason("6F8545DB").contains("CRC without its serial"));
    }

    #[test]
    fn a_crc_that_is_not_eight_upper_case_hex_digits_is_refused() {
        for id in [
            "SLUS-21269_6f8545db",
            "SLUS-21269_6F8545D",
            "SLUS-21269_6F8545DB0",
            "SLUS-21269_6F8545DG",
            "SLUS-21269_",
            "SLUS-21269_0x6F8545",
        ] {
            let reason = check(id).expect_err(id);
            assert!(reason.contains("8 upper-case hex digits"), "{id}: {reason}");
            assert!(reason.contains(&format!("`{id}`")));
        }
    }

    #[test]
    fn anything_else_is_refused_naming_the_id() {
        for id in [
            "",
            "_28703748",
            "slus-21269_28703748",
            "SLUS21269_28703748",
            "SLUS-21269_28703748_1",
            "SLUS-21269-28703748",
            "../SLUS-21269_28703748",
            "SLUS-21269_28703748.ini",
            "SLUS-_28703748",
            "-21269_28703748",
        ] {
            let reason = check(id).expect_err(id);
            assert!(reason.contains(&format!("`{id}`")), "{id}: {reason}");
        }
    }
}
