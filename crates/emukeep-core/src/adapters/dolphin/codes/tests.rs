use super::*;

const CONTENT: &str = "[Gecko]\n$60 fps\n04000000 00000001\n*a comment\n$Skip intro\n04000004 00000002\n[ActionReplay]\n$Infinite health\n0A000000 00000001\n";

#[test]
fn a_code_from_a_content_file_is_added_to_the_end_of_its_section() {
    let user = "# Melee\n\n[Gecko]\n$Existing\n04000008 00000003\n\n[Core]\nCPUCore = 1\n";

    let placed = place(user, CONTENT);

    assert_eq!(
        placed,
        "# Melee\n\n[Gecko]\n$Existing\n04000008 00000003\n$60 fps\n04000000 00000001\n*a comment\n$Skip intro\n04000004 00000002\n\n[Core]\nCPUCore = 1\n[ActionReplay]\n$Infinite health\n0A000000 00000001\n"
    );
}

#[test]
fn placing_a_code_already_present_by_name_changes_nothing() {
    let once = place("", CONTENT);
    assert_eq!(place(&once, CONTENT), once);
    // Present by name, whatever its lines say.
    let other = "[Gecko]\n$60 fps\n0000 1111\n";
    assert_eq!(place(other, "[Gecko]\n$60 fps\n04000000 00000001\n"), other);
}

#[test]
fn a_file_with_no_such_section_gets_it_after_a_line_break_and_keeps_its_line_endings() {
    let placed = place("[Core]\r\nCPUCore = 1", "[Gecko]\n$A\n04000000 00000001\n");
    assert_eq!(
        placed,
        "[Core]\r\nCPUCore = 1\r\n[Gecko]\r\n$A\r\n04000000 00000001\r\n"
    );
}

#[test]
fn enabling_adds_the_name_to_the_enabled_section_once() {
    let text = "[Gecko]\n$A\n0400 0001\n";
    let on = enable(text, &SECTIONS[0], "A");
    assert_eq!(on, "[Gecko]\n$A\n0400 0001\n[Gecko_Enabled]\n$A\n");
    assert_eq!(enable(&on, &SECTIONS[0], "A"), on);
    let more = enable(&on, &SECTIONS[0], "B");
    assert_eq!(more, "[Gecko]\n$A\n0400 0001\n[Gecko_Enabled]\n$A\n$B\n");
}

#[test]
fn a_codes_section_is_found_by_its_name_among_the_codes_of_a_file() {
    let text = "[Gecko_Enabled]\n$A\n[Gecko]\n$B\n00 00\n[ActionReplay]\n$C\n00 00\n";
    let defined = |name| code_section(text, name).map(|kind| kind.defined);
    assert_eq!(defined("A"), None, "enabled is not defined");
    assert_eq!(defined("B"), Some("Gecko"));
    assert_eq!(defined("C"), Some("ActionReplay"));
}

#[test]
fn a_gecko_codes_name_stops_at_the_author_it_credits() {
    let text = "[Gecko]\n$Infinite Health [Ralf]\n0400 0001\n";
    assert_eq!(
        code_section(text, "Infinite Health").map(|kind| kind.defined),
        Some("Gecko")
    );
    assert_eq!(code_section(text, "Infinite Health [Ralf]"), None);
    assert_eq!(
        enable(text, &SECTIONS[0], "Infinite Health"),
        "[Gecko]\n$Infinite Health [Ralf]\n0400 0001\n[Gecko_Enabled]\n$Infinite Health\n"
    );
    // The same code credited to someone else is already there.
    assert_eq!(
        place(text, "[Gecko]\n$Infinite Health [B]\n0400 0002\n"),
        text
    );
}

#[test]
fn an_action_replay_codes_name_keeps_its_brackets() {
    let text = "[ActionReplay]\n$Health [P1]\n0A00 0001\n";
    assert_eq!(
        code_section(text, "Health [P1]").map(|kind| kind.defined),
        Some("ActionReplay")
    );
}

#[test]
fn enabling_a_code_takes_it_out_of_the_disabled_section_dolphin_reads_last() {
    let text = "[Gecko_Disabled]\n$Widescreen\n$Other\n[Core]\nCPUCore = 1\n";
    let on = enable(text, &SECTIONS[0], "Widescreen");
    assert_eq!(
        on,
        "[Gecko_Disabled]\n$Other\n[Core]\nCPUCore = 1\n[Gecko_Enabled]\n$Widescreen\n"
    );
    assert_eq!(enable(&on, &SECTIONS[0], "Widescreen"), on);
    // Only the section of the code's own kind.
    let ar = "[ActionReplay_Disabled]\n$Widescreen\n";
    assert!(enable(ar, &SECTIONS[0], "Widescreen").starts_with(ar));
}
