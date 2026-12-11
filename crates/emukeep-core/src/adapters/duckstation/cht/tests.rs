use super::*;

#[test]
fn a_code_is_named_by_the_line_in_brackets_above_its_lines() {
    let text = "[60 FPS]\nType = Gameshark\n8001FF00 0002\n[Skip Logos]\nDescription = Starts at the menu\n80010000 0000\n";
    assert_eq!(names(text), ["60 FPS", "Skip Logos"]);
}

#[test]
fn a_name_is_taken_without_the_space_around_it_and_a_line_that_is_not_a_name_is_skipped() {
    let text = "[ spaced ]\n80010000 0000\n[]\n[ ]\n[x\n[y]z\n[a [b] c]\n80010000 0000\n";
    assert_eq!(names(text), ["spaced", "a [b] c"]);
}

#[test]
fn a_code_with_no_lines_of_code_or_marked_ignore_is_not_there() {
    let text = "[Empty]\nDescription = nothing\n[Ignored]\nIgnore = true\n80010000 0000\n[Kept]\nIgnore = false\n80010000 0000\n[Odd]\nIgnore = maybe\n80010000 0000\n";
    assert_eq!(names(text), ["Kept", "Odd"]);
}

#[test]
fn a_manually_activated_code_is_not_one_enable_turns_on() {
    let text = "[Manual]\nActivation = Manual\n80010000 0000\n[Start]\nActivation = StartFrame\n80010000 0000\n[Odd]\nActivation = Never\n80010000 0000\n";
    assert_eq!(names(text), ["Start", "Odd"]);
    assert_eq!(
        names("#activation=Manual\n[A]\n80010000 0000\n"),
        Vec::<String>::new(),
        "the legacy line says it too"
    );
}

#[test]
fn a_later_code_of_the_same_name_replaces_the_earlier() {
    let text = "[A]\nActivation = Manual\n80010000 0000\n[B]\n80010000 0000\n[A]\n80010000 0001\n";
    // The later A is not manual, so it counts, in the place of the first.
    assert_eq!(names(text), ["A", "B"]);
}

#[test]
fn comments_are_skipped_and_a_comment_ends_a_line_unless_escaped() {
    let text = "# note\n; note\n[A] # not part of the name? it is\n80010000 0000\n[B]\nIgnore = true # on purpose\n80010000 0000\n[C]\nDescription = a \\# b\n80010000 0000 ; code\n";
    // The first line of `[A] # ...` does not end in `]`, so it is not a name.
    assert_eq!(names(text), ["C"]);
}

#[test]
fn a_legacy_group_is_in_front_of_the_name_of_the_code_it_starts_with() {
    assert_eq!(
        names("#group=Items\n[Max Gil]\n80040000 FFFF\n"),
        ["Items\\Max Gil"]
    );
    // A group named after a code's lines is gone when that code ends: DuckStation uses it up.
    assert_eq!(
        names("[A]\n80040000 FFFF\n#group=Late\n[B]\n80040000 FFFF\n"),
        ["A", "B"]
    );
}

#[test]
fn lines_with_carriage_returns_and_spaces_are_read_like_any_others() {
    assert_eq!(
        names("[A]\r\n  80040000 FFFF  \r\n\r\n[B]\r\n80040000 FFFF\r\n"),
        ["A", "B"]
    );
}

#[test]
fn the_files_of_a_game_are_called_for_its_serial_and_end_in_cht_in_lower_case() {
    for name in [
        "SLUS-00594.cht",
        "SLUS-00594_0123456789ABCDEF.cht",
        "SLUS-00594-notes.cht",
    ] {
        assert!(is_for_game(name, "SLUS-00594"), "{name}");
    }
    for name in [
        "slus-00594.cht",
        "SLUS-00594.CHT",
        "SLUS-00594.cht.bak",
        "SLUS-00594cht",
        "SLUS-00595.cht",
        "old_SLUS-00594.cht",
        ".cht",
        "SLUS-00594",
    ] {
        assert!(!is_for_game(name, "SLUS-00594"), "{name}");
    }
}
