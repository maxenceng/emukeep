use super::*;

const FRAGMENT: &str = "[Gecko]\n$60 fps\n04000000 00000001\n*a comment\n$Skip intro\n04000004 00000002\n[ActionReplay]\n$Infinite health\n0A000000 00000001\n";

#[test]
fn a_code_from_a_fragment_is_added_to_the_end_of_its_section() {
    let user = "# Melee\n\n[Gecko]\n$Existing\n04000008 00000003\n\n[Core]\nCPUCore = 1\n";

    let placed = place(user, FRAGMENT);

    assert_eq!(
        placed,
        "# Melee\n\n[Gecko]\n$Existing\n04000008 00000003\n$60 fps\n04000000 00000001\n*a comment\n$Skip intro\n04000004 00000002\n\n[Core]\nCPUCore = 1\n[ActionReplay]\n$Infinite health\n0A000000 00000001\n"
    );
}

#[test]
fn placing_a_code_already_present_by_name_changes_nothing() {
    let once = place("", FRAGMENT);
    assert_eq!(place(&once, FRAGMENT), once);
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
    let on = enable(text, "Gecko_Enabled", "A");
    assert_eq!(on, "[Gecko]\n$A\n0400 0001\n[Gecko_Enabled]\n$A\n");
    assert_eq!(enable(&on, "Gecko_Enabled", "A"), on);
    let more = enable(&on, "Gecko_Enabled", "B");
    assert_eq!(more, "[Gecko]\n$A\n0400 0001\n[Gecko_Enabled]\n$A\n$B\n");
}

#[test]
fn a_codes_section_is_found_by_its_name_among_the_codes_of_a_file() {
    let text = "[Gecko_Enabled]\n$A\n[Gecko]\n$B\n00 00\n[ActionReplay]\n$C\n00 00\n";
    assert_eq!(code_section(text, "A"), None, "enabled is not defined");
    assert_eq!(code_section(text, "B"), Some("Gecko"));
    assert_eq!(code_section(text, "C"), Some("ActionReplay"));
}
