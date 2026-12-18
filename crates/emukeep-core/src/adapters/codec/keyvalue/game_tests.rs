use super::*;
use crate::adapters::codec::{Format, open};

fn key(section: &str, key: &str) -> NativeKey {
    NativeKey::new("custom.ini", Some(section), key)
}

fn game(text: &str) -> Box<dyn Codec> {
    open(Format::QtIniGame, "custom.ini", text).unwrap()
}

const GLOBAL: &str = "[Renderer]\nresolution_setup\\use_global=true\nasync\\use_global=true\n";

#[test]
fn a_set_writes_use_global_then_default_then_the_value() {
    let mut f = game("");
    f.set(&key("Renderer", "resolution_setup"), &Value::Integer(6))
        .unwrap();
    assert_eq!(
        f.render(),
        "[Renderer]\nresolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=6\n"
    );
}

#[test]
fn a_set_over_a_key_that_follows_the_global_value_turns_it_on_in_place() {
    let mut f = game(GLOBAL);
    f.set(&key("Renderer", "resolution_setup"), &Value::Integer(6))
        .unwrap();
    assert_eq!(
        f.render(),
        "[Renderer]\nresolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=6\nasync\\use_global=true\n"
    );
}

#[test]
fn a_set_adds_to_the_end_of_its_section_and_fills_in_what_is_missing() {
    let mut f = game("[Renderer]\nb\\use_global=false\nb=2\n[System]\nz=1\n");
    f.set(&key("Renderer", "b"), &Value::Integer(2)).unwrap();
    assert_eq!(
        f.render(),
        "[Renderer]\nb\\use_global=false\nb\\default=false\nb=2\n[System]\nz=1\n"
    );
    f.set(&key("Renderer", "a"), &Value::Integer(1)).unwrap();
    assert!(
        f.render()
            .starts_with("[Renderer]\nb\\use_global=false\nb\\default=false\nb=2\na\\use_global=false\na\\default=false\na=1\n[System]")
    );
}

#[test]
fn a_held_value_is_not_written_again() {
    let text = "[R]\nk\\use_global=false\nk\\default=false\nk=3\n";
    let mut f = game(text);
    f.set(&key("R", "k"), &Value::Integer(3)).unwrap();
    assert_eq!(f.render(), text);
    assert_eq!(f.get(&key("R", "k")).unwrap(), Some(Value::Integer(3)));
}

#[test]
fn a_value_counts_only_when_use_global_is_false_and_default_is_not_true() {
    let f = game(
        "[R]\na\\use_global=true\na=1\nb\\use_global=false\nb\\default=true\nb=2\nc=3\nd\\use_global=false\nd\\default=false\nd=4\n",
    );
    for ignored in ["a", "b", "c", "absent"] {
        assert_eq!(f.get(&key("R", ignored)).unwrap(), None, "{ignored}");
    }
    assert_eq!(f.get(&key("R", "d")).unwrap(), Some(Value::Integer(4)));
}

#[test]
fn an_unset_goes_back_to_the_global_value_the_way_an_unticked_box_does() {
    let mut f = game("[R]\nk\\use_global=false\nk\\default=false\nk=3\nj=1\n");
    f.unset(&key("R", "k")).unwrap();
    assert_eq!(f.render(), "[R]\nk\\use_global=true\nj=1\n");
}

#[test]
fn an_unset_leaves_use_global_true_alone_and_an_absent_key_changes_nothing() {
    let mut f = game(GLOBAL);
    f.unset(&key("Renderer", "async")).unwrap();
    assert_eq!(f.render(), GLOBAL);
    f.unset(&key("Renderer", "absent")).unwrap();
    assert_eq!(f.render(), GLOBAL);
}

#[test]
fn an_unset_of_a_value_without_use_global_adds_it_where_the_lines_were() {
    let mut f = game("[R]\nk\\default=false\nk=3\nj=1\n");
    f.unset(&key("R", "k")).unwrap();
    assert_eq!(f.render(), "[R]\nk\\use_global=true\nj=1\n");
}

#[test]
fn a_file_with_no_edits_renders_byte_identical() {
    let text = "\u{feff}[R]\r\nk\\use_global=false\r\n\r\nk=3";
    assert_eq!(game(text).render(), text);
}
