use super::*;

const YAML: &str = "- name: \"Three Discs\"
  localizedName: \"3\"
  saveName: \"Three Discs (USA)\"
  serials:
    - SCUS-00003 # Disc 1
    - SCUS-00004 # Disc 2
    - \"SCUS-00005\"
- name: \"Two Discs\"
  serials:
    - SLUS-00001
    - SLUS-00002
  saveName: \"Two Discs (USA)\"
- name: \"Shares A Disc\"
  serials:
    - SLUS-00002
    - SLUS-00009
";

#[test]
fn a_later_disc_names_the_first_discs_serial_and_a_first_disc_or_a_lone_game_names_none() {
    assert_eq!(
        first_disc_of(YAML, "SCUS-00004").as_deref(),
        Some("SCUS-00003")
    );
    assert_eq!(
        first_disc_of(YAML, "SCUS-00005").as_deref(),
        Some("SCUS-00003")
    );
    assert_eq!(
        first_disc_of(YAML, "SLUS-00002").as_deref(),
        Some("SLUS-00001")
    );
    assert_eq!(first_disc_of(YAML, "SCUS-00003"), None);
    assert_eq!(first_disc_of(YAML, "SLUS-00001"), None);
    assert_eq!(first_disc_of(YAML, "SLUS-00594"), None);
    assert_eq!(first_disc_of("", "SCUS-00004"), None);
}

#[test]
fn a_serial_already_in_an_earlier_set_is_not_a_member_of_a_later_one() {
    // The third set lists SLUS-00002 again: DuckStation keeps it in the second.
    assert_eq!(first_disc_of(YAML, "SLUS-00009").as_deref(), None);
    assert_eq!(
        first_disc_of(YAML, "SLUS-00002").as_deref(),
        Some("SLUS-00001")
    );
}

#[test]
fn an_empty_or_repeated_serial_is_not_a_disc_and_cannot_be_the_first() {
    let yaml =
        "- name: a\n  serials:\n    - \"\"\n    - SCUS-00001\n    - SCUS-00001\n    - SCUS-00002\n";
    assert_eq!(
        first_disc_of(yaml, "SCUS-00002").as_deref(),
        Some("SCUS-00001")
    );
    assert_eq!(first_disc_of(yaml, "SCUS-00001"), None);
}

#[test]
fn a_serials_key_is_found_wherever_the_set_keeps_it_and_other_keys_end_the_list() {
    let yaml = "- serials:\n  - SCUS-00001\n  - SCUS-00002\n  name: a\n  note:\n    - SCUS-00003\n- name: b\n  serials:\n    - SCUS-00010\n    - SCUS-00011\n";
    assert_eq!(
        first_disc_of(yaml, "SCUS-00002").as_deref(),
        Some("SCUS-00001")
    );
    assert_eq!(
        first_disc_of(yaml, "SCUS-00003"),
        None,
        "a list under another key"
    );
    assert_eq!(
        first_disc_of(yaml, "SCUS-00011").as_deref(),
        Some("SCUS-00010")
    );
}

#[test]
fn a_comment_after_a_serial_or_a_line_of_its_own_is_not_part_of_it() {
    let yaml = "# sets\n- name: a\n  serials:\n    # discs\n    - SCUS-00001   # first\n    - 'SCUS-00002' # second\n    - SCUS-00003#glued\n";
    assert_eq!(
        first_disc_of(yaml, "SCUS-00002").as_deref(),
        Some("SCUS-00001")
    );
    assert_eq!(
        first_disc_of(yaml, "SCUS-00003#glued").as_deref(),
        Some("SCUS-00001"),
        "a # with no space before it is text"
    );
}

#[test]
fn a_list_written_on_the_key_line_is_read_too() {
    let yaml = "- name: a\n  serials: [SCUS-00001, \"SCUS-00002\"]\n- name: b\n  serials: []\n";
    assert_eq!(
        first_disc_of(yaml, "SCUS-00002").as_deref(),
        Some("SCUS-00001")
    );
}
