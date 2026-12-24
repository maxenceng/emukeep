//! A name that is taken, tried again with ` (2)`, ` (3)` before its extension.

/// `name` for the first try, then `name (2)`, `name (3)` with the number before the last extension.
pub fn numbered(name: &str, attempt: u32) -> String {
    if attempt <= 1 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} ({attempt}).{extension}"),
        _ => format!("{name} ({attempt})"),
    }
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn the_number_goes_before_the_last_extension() {
        assert_eq!(numbered("a.nsp", 1), "a.nsp");
        assert_eq!(numbered("a.nsp", 2), "a (2).nsp");
        assert_eq!(numbered("a.nsp", 10), "a (10).nsp");
        assert_eq!(numbered("Game.part1.rar", 3), "Game.part1 (3).rar");
        assert_eq!(numbered("Game", 2), "Game (2)");
        assert_eq!(numbered(".hidden", 2), ".hidden (2)");
    }
}
