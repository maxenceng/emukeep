use super::*;
use crate::adapters::codec::{Format, open};

fn key(section: Option<&str>, key: &str) -> NativeKey {
    NativeKey::new("config.toml", section, key)
}

fn toml(text: &str) -> Box<dyn Codec> {
    open(Format::Toml, "config.toml", text).unwrap()
}

const DOC: &str = "# shadPS4\r\ntop = 1\r\n\r\n[GPU]\r\n  screenWidth   = 1280 # px\r\n  vblank = true\r\n\r\n[General]\r\nname = 'x'\r\n";

#[test]
fn an_unedited_file_renders_untouched() {
    for text in [
        DOC,
        "",
        "a=1",
        "\u{feff}[a]\nb = [1,\n 2]\n",
        "[[x]]\nn=1\n[[x]]\nn=2\n",
    ] {
        assert_eq!(toml(text).render(), text);
    }
}

#[test]
fn values_are_read() {
    let f = toml(DOC);
    assert_eq!(f.get(&key(None, "top")).unwrap(), Some(Value::Integer(1)));
    assert_eq!(
        f.get(&key(Some("GPU"), "vblank")).unwrap(),
        Some(Value::Boolean(true))
    );
    assert_eq!(
        f.get(&key(Some("General"), "name")).unwrap(),
        Some(Value::String("x".into()))
    );
    assert_eq!(f.get(&key(Some("GPU"), "none")).unwrap(), None);
    assert_eq!(f.get(&key(Some("Nope/Deeper"), "k")).unwrap(), None);
}

#[test]
fn a_nested_table_and_an_array_of_tables_item_are_reached_by_path() {
    let f = toml("[a.b]\nk = 1\n[[x]]\nn = 1\n[[x]]\nn = 2\n");
    assert_eq!(
        f.get(&key(Some("a/b"), "k")).unwrap(),
        Some(Value::Integer(1))
    );
    assert_eq!(
        f.get(&key(Some("x/1"), "n")).unwrap(),
        Some(Value::Integer(2))
    );
}

#[test]
fn setting_changes_only_the_value_bytes() {
    let mut f = toml(DOC);
    f.set(&key(Some("GPU"), "screenWidth"), &Value::Integer(1920))
        .unwrap();
    assert_eq!(f.render(), DOC.replace("1280", "1920"));
}

#[test]
fn a_held_value_changes_nothing() {
    let mut f = toml(DOC);
    f.set(&key(Some("General"), "name"), &Value::String("x".into()))
        .unwrap();
    f.set(&key(Some("GPU"), "vblank"), &Value::Boolean(true))
        .unwrap();
    assert_eq!(f.render(), DOC);
}

#[test]
fn a_missing_key_goes_after_the_last_entry_styled_like_it() {
    let mut f = toml(DOC);
    f.set(&key(Some("GPU"), "fullscreen"), &Value::Boolean(false))
        .unwrap();
    assert_eq!(
        f.render(),
        DOC.replace(
            "vblank = true\r\n",
            "vblank = true\r\n  fullscreen = false\r\n"
        )
    );
}

#[test]
fn a_key_added_to_an_empty_table_goes_under_its_header() {
    let mut f = toml("[a]\n[b]\nx = 1\n");
    f.set(&key(Some("a"), "k"), &Value::String("v\"".into()))
        .unwrap();
    assert_eq!(f.render(), "[a]\nk = \"v\\\"\"\n[b]\nx = 1\n");
}

#[test]
fn a_key_added_at_the_end_of_an_unterminated_file() {
    let mut f = toml("[a]\nk = 1");
    f.set(&key(Some("a"), "j"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "[a]\nk = 1\nj = 2");
}

#[test]
fn a_top_level_key_goes_after_the_other_top_level_keys() {
    let mut f = toml("# c\na = 1\n\n[t]\nx = 1\n");
    f.set(&key(None, "b"), &Value::Float(1.5)).unwrap();
    assert_eq!(f.render(), "# c\na = 1\nb = 1.5\n\n[t]\nx = 1\n");
    let mut empty = toml("# c\n[t]\nx = 1\n");
    empty.set(&key(None, "b"), &Value::Integer(1)).unwrap();
    assert_eq!(empty.render(), "# c\nb = 1\n[t]\nx = 1\n");
}

#[test]
fn a_missing_section_is_added_at_the_end() {
    let mut f = toml("[a]\nk = 1\n\n[b]\nx = 1\n");
    f.set(&key(Some("c.d/e"), "n"), &Value::Boolean(false))
        .unwrap();
    assert_eq!(
        f.render(),
        "[a]\nk = 1\n\n[b]\nx = 1\n\n[\"c.d\".e]\nn = false\n"
    );
}

#[test]
fn a_section_for_an_implicit_parent_is_added_at_the_end() {
    let mut f = toml("[a.b]\nk = 1\n");
    f.set(&key(Some("a"), "j"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "[a.b]\nk = 1\n\n[a]\nj = 2\n");
}

#[test]
fn unsetting_removes_only_its_line() {
    let mut f = toml(DOC);
    f.unset(&key(Some("GPU"), "screenWidth")).unwrap();
    assert_eq!(
        f.render(),
        DOC.replace("  screenWidth   = 1280 # px\r\n", "")
    );
}

#[test]
fn unsetting_an_absent_key_changes_nothing() {
    let mut f = toml(DOC);
    f.unset(&key(Some("GPU"), "zz")).unwrap();
    f.unset(&key(Some("Nope"), "k")).unwrap();
    assert_eq!(f.render(), DOC);
}

#[test]
fn a_plain_value_will_not_replace_a_table_or_array() {
    let text = "arr = [1, 2]\ninl = { a = 1 }\n[t]\nx = 1\n";
    let mut f = toml(text);
    for k in [key(None, "t"), key(None, "arr"), key(None, "inl")] {
        assert!(f.set(&k, &Value::Integer(1)).unwrap_err().line.is_some());
    }
    assert_eq!(f.render(), text);
}

#[test]
fn a_path_through_a_plain_value_is_refused() {
    let mut f = toml("a = 1\n");
    assert!(f.set(&key(Some("a"), "k"), &Value::Integer(1)).is_err());
    assert!(f.get(&key(Some("a/b"), "k")).is_err());
}

#[test]
fn a_value_inside_an_inline_table_can_be_replaced_but_not_removed() {
    let mut f = toml("inl = { a = 1, b = 2 }\n");
    f.set(&key(Some("inl"), "b"), &Value::Integer(3)).unwrap();
    assert_eq!(f.render(), "inl = { a = 1, b = 3 }\n");
    assert!(f.unset(&key(Some("inl"), "b")).is_err());
    assert!(f.set(&key(Some("inl"), "c"), &Value::Integer(3)).is_err());
}

#[test]
fn a_file_that_does_not_parse_is_refused_with_name_and_line() {
    let err = open(Format::Toml, "config.toml", "[a]\nk = 1\nk2 = \n")
        .err()
        .unwrap();
    assert_eq!((err.file.as_str(), err.line), ("config.toml", Some(3)));
}

#[test]
fn a_key_written_twice_is_refused_at_parse_because_toml_forbids_it() {
    let err = open(Format::Toml, "config.toml", "[a]\nk = 1\nk = 2\n")
        .err()
        .unwrap();
    assert_eq!(err.line, Some(3));
}
