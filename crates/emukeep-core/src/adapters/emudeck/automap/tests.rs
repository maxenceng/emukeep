use super::*;

#[test]
fn false_is_off_and_true_is_on() {
    for deck in [false, true] {
        assert!(!is_on(Some("false"), deck), "false, deck {deck}");
        assert!(is_on(Some("true"), deck), "true, deck {deck}");
    }
}

#[test]
fn an_empty_or_unset_variable_is_on_except_on_a_deck() {
    for var in [Some(""), None] {
        assert!(is_on(var, false), "{var:?} off a Deck");
        assert!(!is_on(var, true), "{var:?} on a Deck");
    }
}

#[test]
fn null_and_anything_but_the_exact_text_false_is_on_on_every_machine() {
    for var in ["null", "True", "False", "FALSE", "0", " false", "no"] {
        for deck in [false, true] {
            assert!(is_on(Some(var), deck), "{var:?}, deck {deck}");
        }
    }
}
