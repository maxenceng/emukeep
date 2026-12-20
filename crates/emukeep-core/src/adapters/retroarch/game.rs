//! RetroArch's native id: the content file's name without its extension, which names the game's
//! `<Core>/<name>.cfg`, `.opt`, `.rmp`, `.cht` and `.slangp` (`path_basename` of the content
//! path in `config_load_override`, `config_load_remap`, `runloop_init_core_options_path`,
//! `cheat_manager_get_game_specific_filename` and the shader auto-presets). RetroArch builds
//! those paths by joining, so an id with a `/` would name a folder (a `\` is refused with it), and
//! one that is empty or `.` or `..` names no file at all.

use super::names::is_part;

/// Whether `id` can be the name of a file; the reason, naming `id`, when it cannot.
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
