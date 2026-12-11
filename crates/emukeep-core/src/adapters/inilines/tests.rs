use super::*;

#[test]
fn a_line_is_added_after_the_last_line_of_its_section_that_is_not_blank() {
    let text = "[Patches]\nEnable = a\n\n[Cheats]\nEnable = c\n";
    assert_eq!(
        append(text, "Patches", &["Enable = b".to_owned()]),
        "[Patches]\nEnable = a\nEnable = b\n\n[Cheats]\nEnable = c\n"
    );
}

#[test]
fn a_section_that_is_not_there_is_added_at_the_end_and_line_endings_are_kept() {
    assert_eq!(
        append("[EmuCore]\r\nA = 1", "Patches", &["Enable = b".to_owned()]),
        "[EmuCore]\r\nA = 1\r\n[Patches]\r\nEnable = b\r\n"
    );
}

#[test]
fn lines_are_removed_from_their_section_only_and_the_header_stays() {
    let text =
        "[Patches]\nDisable = a\nEnable = a\nDisable = b\nDisable = a\n[Other]\nDisable = a\n";
    let without = remove_lines(text, "Patches", |line| line == "Disable = a");
    assert_eq!(
        without,
        "[Patches]\nEnable = a\nDisable = b\n[Other]\nDisable = a\n"
    );
    let empty = remove_lines("[Patches]\nDisable = a\n", "Patches", |_| true);
    assert_eq!(empty, "[Patches]\n");
}

#[test]
fn nothing_to_remove_changes_nothing_byte_for_byte() {
    let text = "[Patches]\r\nEnable = a\r\n[X]\r\nk = v";
    assert_eq!(remove_lines(text, "Patches", |_| false), text);
}
