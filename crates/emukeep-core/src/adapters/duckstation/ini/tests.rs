use super::*;

const TEXT: &str = "[Patches]\nEnable = A\n# Enable = comment\n[Other]\nEnable = X\n[Patches]\r\n Enable = B=C  \r\nenable = lower\nEnable=\"D # not a comment\"\nEnable = E ; trailing\n[Cheats\nEnable = F\n";

#[test]
fn values_come_from_every_section_of_the_name_in_order_and_with_their_case() {
    assert_eq!(
        values(TEXT, "Patches", "Enable"),
        ["A", "B=C", "D # not a comment", "E", "F"],
        "a section that is not closed does not open another"
    );
    assert_eq!(values(TEXT, "patches", "Enable"), Vec::<String>::new());
    assert_eq!(values(TEXT, "Patches", "enable"), ["lower"]);
    assert_eq!(first(TEXT, "Other", "Enable").as_deref(), Some("X"));
    assert_eq!(first(TEXT, "Cheats", "Enable"), None);
}

#[test]
fn a_value_ends_at_a_comment_mark_unless_it_is_in_quotes() {
    let at = |line: &str| first(&format!("[S]\n{line}\n"), "S", "K");
    assert_eq!(at("K = a # b").as_deref(), Some("a"));
    assert_eq!(at("K = a;b").as_deref(), Some("a"));
    assert_eq!(at("K = \"a # b\"").as_deref(), Some("a # b"));
    assert_eq!(
        at("K = \"a\" # b").as_deref(),
        Some("\"a\""),
        "only a value wholly in quotes"
    );
    assert_eq!(at("K =").as_deref(), Some(""));
    assert_eq!(at("K = \"").as_deref(), Some("\""));
}

#[test]
fn a_value_is_written_in_quotes_only_when_a_comment_mark_would_cut_it() {
    assert_eq!(written("60 FPS"), "60 FPS");
    assert_eq!(written("Fix #2"), "\"Fix #2\"");
    assert_eq!(written("a;b"), "\"a;b\"");
    assert_eq!(
        first(&format!("[S]\nK = {}\n", written("Fix #2")), "S", "K").as_deref(),
        Some("Fix #2")
    );
}

#[test]
fn a_boolean_is_what_duckstation_reads_as_true() {
    for word in ["true", "TRUE", "Yes", "on", "1", "Enabled"] {
        assert!(is_true(word), "{word}");
    }
    for word in ["false", "0", "", "t", "y", "2", "tru"] {
        assert!(!is_true(word), "{word}");
    }
}
