use crate::adapters::{AdapterError, launched};

pub(super) fn check(id: &str) -> Result<(), String> {
    let id_chars = |text: &str| {
        text.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    };
    if id.len() == 6 && id_chars(id) {
        return Ok(());
    }
    let reason = match id.split_once('r') {
        Some((game, revision))
            if game.len() == 6
                && id_chars(game)
                && !revision.is_empty()
                && revision.bytes().all(|b| b.is_ascii_digit()) =>
        {
            "is a revision id"
        }
        _ if id.len() == 3 && id_chars(id) => "is a 3-character prefix id",
        _ => "is not a Game ID",
    };
    Err(format!(
        "`{id}` {reason}: Dolphin's native id is the 6-character Game ID, such as GALE01"
    ))
}

pub(super) fn id_in_disc(path: &std::path::Path) -> Result<Option<String>, AdapterError> {
    let extension = path
        .extension()
        .map(|ext| ext.to_ascii_lowercase())
        .and_then(|ext| ext.into_string().ok());
    if !matches!(
        extension.as_deref(),
        Some("iso" | "gcm" | "wbfs" | "rvz" | "wia")
    ) {
        return Ok(None);
    }
    let bytes = launched::head(path, 0x206)?;
    let at = match bytes.get(..4) {
        Some(b"WBFS") => 0x200,
        Some(b"RVZ\x01" | b"WIA\x01") => 0x58,
        Some(b"\x01\xc0\x0b\xb1" | b"CISO" | b"\xae\x0f\x38\xa2") => return Ok(None),
        _ => 0,
    };
    let id = bytes
        .get(at..at + 6)
        .and_then(|id| std::str::from_utf8(id).ok())
        .filter(|id| check(id).is_ok());
    Ok(id.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn a_six_character_game_id_is_accepted() {
        for id in ["GALE01", "RSBE01", "R8PE01", "G2FE78"] {
            assert_eq!(check(id), Ok(()), "{id}");
        }
    }

    #[test]
    fn a_prefix_a_revision_and_anything_else_are_refused_with_the_reason() {
        let reason = |id| check(id).expect_err(id);
        assert!(reason("GAL").contains("3-character prefix"));
        assert!(reason("GALE01r2").contains("revision"));
        assert!(
            reason("GALE01r").contains("not a Game ID"),
            "no revision number"
        );
        for id in [
            "",
            "GALE0",
            "GALE011",
            "gale01",
            "GALE0!",
            "../GAL",
            "GALE01.ini",
        ] {
            assert!(reason(id).contains("not a Game ID"), "{id}");
            assert!(reason(id).contains(&format!("`{id}`")));
        }
    }
}
