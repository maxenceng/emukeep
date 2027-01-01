use super::names::is_part;

pub(super) fn check(id: &str) -> Result<(), String> {
    if is_part(id) {
        return Ok(());
    }
    Err(format!(
        "`{id}` cannot be RetroArch's native id: it is the content file's name without its \
         extension (`Sonic Adventure` for `Sonic Adventure.cue`), so it is not empty, `.` or \
         `..`, and holds no `/` or `\\`"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_is_an_id_and_an_empty_one_or_one_with_a_slash_is_not() {
        assert_eq!(check("Sonic Adventure (USA)"), Ok(()));
        assert_eq!(check("a.b"), Ok(()));
        for id in ["", "a/b", "/a", "..", ".", "a\\b"] {
            let reason = check(id).expect_err(id);
            assert!(reason.contains(&format!("`{id}`")), "{reason}");
        }
    }
}
