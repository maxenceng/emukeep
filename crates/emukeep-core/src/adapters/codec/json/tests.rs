use super::*;
use crate::adapters::codec::{Format, open};

fn key(section: Option<&str>, key: &str) -> NativeKey {
    NativeKey::new("Config.json", section, key)
}

fn json(text: &str) -> Box<dyn Codec> {
    open(Format::Json, "Config.json", text).unwrap()
}

const DOC: &str = "{\n  \"version\": 70,\n  \"graphics\": {\n    \"scale\": 1,\n    \"vsync\": true\n  },\n  \"list\": [\n    {\"id\": 1},\n    {\"id\": 2}\n  ]\n}\n";

#[test]
fn an_unedited_file_renders_untouched() {
    for text in [
        DOC,
        "{}",
        "\u{feff}{\r\n\t\"a\" :1\r\n}",
        "[1,2]",
        "{\"a\":1}\n\n\n",
    ] {
        assert_eq!(json(text).render(), text);
    }
}

#[test]
fn values_are_read_at_a_path() {
    let f = json(DOC);
    assert_eq!(
        f.get(&key(None, "version")).unwrap(),
        Some(Value::Integer(70))
    );
    assert_eq!(
        f.get(&key(Some("graphics"), "vsync")).unwrap(),
        Some(Value::Boolean(true))
    );
    assert_eq!(
        f.get(&key(Some("list/1"), "id")).unwrap(),
        Some(Value::Integer(2))
    );
    assert_eq!(f.get(&key(Some("graphics"), "none")).unwrap(), None);
    assert_eq!(f.get(&key(Some("nope/deeper"), "x")).unwrap(), None);
}

#[test]
fn an_array_item_is_a_numeric_key() {
    let f = json("{\"a\": [\"x\", \"y\"]}");
    assert_eq!(
        f.get(&key(Some("a"), "1")).unwrap(),
        Some(Value::String("y".into()))
    );
}

#[test]
fn only_the_value_bytes_change_and_version_stays() {
    let mut f = json(DOC);
    f.set(&key(Some("graphics"), "scale"), &Value::Integer(3))
        .unwrap();
    assert_eq!(f.render(), DOC.replace("\"scale\": 1", "\"scale\": 3"));
}

#[test]
fn a_held_value_changes_nothing() {
    let mut f = json(DOC);
    f.set(&key(Some("graphics"), "vsync"), &Value::Boolean(true))
        .unwrap();
    f.set(&key(None, "version"), &Value::Integer(70)).unwrap();
    assert_eq!(f.render(), DOC);
}

#[test]
fn a_key_added_to_a_multiline_object_copies_its_neighbours() {
    let mut f = json(DOC);
    f.set(&key(Some("graphics"), "fov"), &Value::Float(1.5))
        .unwrap();
    assert_eq!(
        f.render(),
        DOC.replace("\"vsync\": true\n", "\"vsync\": true,\n    \"fov\": 1.5\n")
    );
}

#[test]
fn a_key_added_to_the_root_goes_at_its_end() {
    let mut f = json(DOC);
    f.set(&key(None, "name"), &Value::String("a \"b\"".into()))
        .unwrap();
    assert_eq!(
        f.render(),
        DOC.replace("  ]\n}", "  ],\n  \"name\": \"a \\\"b\\\"\"\n}")
    );
}

#[test]
fn a_trailing_comma_style_is_kept() {
    let mut f = json("{\n\t\"a\": 1,\n}");
    f.set(&key(None, "b"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "{\n\t\"a\": 1,\n\t\"b\": 2,\n}");
}

#[test]
fn a_key_added_to_a_single_line_object_stays_on_the_line() {
    let mut f = json("{\"a\":1, \"b\":2}");
    f.set(&key(None, "c"), &Value::Integer(3)).unwrap();
    assert_eq!(f.render(), "{\"a\":1, \"b\":2, \"c\":3}");
}

#[test]
fn a_key_added_to_an_empty_object() {
    let mut flat = json("{}");
    flat.set(&key(None, "a"), &Value::Integer(1)).unwrap();
    assert_eq!(flat.render(), "{\"a\": 1}");

    let mut tall = json("{\n  \"o\": {\n  },\n  \"p\": 1\n}");
    tall.set(&key(Some("o"), "a"), &Value::Integer(1)).unwrap();
    assert_eq!(
        tall.render(),
        "{\n  \"o\": {\n    \"a\": 1\n  },\n  \"p\": 1\n}"
    );
}

#[test]
fn a_missing_section_is_added_nested_at_the_end() {
    let mut f = json("{\n  \"a\": 1\n}\n");
    f.set(&key(Some("x/y"), "k"), &Value::Boolean(false))
        .unwrap();
    assert_eq!(
        f.render(),
        "{\n  \"a\": 1,\n  \"x\": {\n    \"y\": {\n      \"k\": false\n    }\n  }\n}\n"
    );
}

#[test]
fn unsetting_a_middle_member_removes_its_line() {
    let mut f = json("{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3\n}");
    f.unset(&key(None, "b")).unwrap();
    assert_eq!(f.render(), "{\n  \"a\": 1,\n  \"c\": 3\n}");
}

#[test]
fn unsetting_the_last_member_takes_the_comma_before_it() {
    let mut f = json("{\n  \"a\": 1,\n  \"b\": 2\n}");
    f.unset(&key(None, "b")).unwrap();
    assert_eq!(f.render(), "{\n  \"a\": 1\n}");
}

#[test]
fn unsetting_the_only_member_leaves_the_braces_on_their_lines() {
    let mut f = json("{\n  \"a\": 1\n}\n");
    f.unset(&key(None, "a")).unwrap();
    assert_eq!(f.render(), "{\n}\n");
}

#[test]
fn unsetting_on_a_single_line() {
    let mut f = json("{\"a\": 1, \"b\": 2, \"c\": 3}");
    f.unset(&key(None, "a")).unwrap();
    assert_eq!(f.render(), "{\"b\": 2, \"c\": 3}");
    f.unset(&key(None, "c")).unwrap();
    assert_eq!(f.render(), "{\"b\": 2}");
    f.unset(&key(None, "b")).unwrap();
    assert_eq!(f.render(), "{}");
}

#[test]
fn unsetting_with_a_trailing_comma_keeps_the_style() {
    let mut f = json("{\n  \"a\": 1,\n  \"b\": 2,\n}");
    f.unset(&key(None, "b")).unwrap();
    assert_eq!(f.render(), "{\n  \"a\": 1,\n}");
}

#[test]
fn unsetting_an_absent_key_or_path_changes_nothing() {
    let mut f = json(DOC);
    f.unset(&key(None, "zzz")).unwrap();
    f.unset(&key(Some("a/b/c"), "zzz")).unwrap();
    assert_eq!(f.render(), DOC);
}

#[test]
fn unsetting_an_array_item() {
    let mut f = json("{\n  \"a\": [\n    1,\n    2\n  ]\n}");
    f.unset(&key(Some("a"), "0")).unwrap();
    assert_eq!(f.render(), "{\n  \"a\": [\n    2\n  ]\n}");
}

#[test]
fn a_plain_value_will_not_replace_an_object_or_array() {
    let mut f = json(DOC);
    for k in [key(None, "graphics"), key(None, "list")] {
        let err = f.set(&k, &Value::Integer(1)).unwrap_err();
        assert!(err.line.is_some());
    }
    assert_eq!(f.render(), DOC);
}

#[test]
fn a_path_through_a_plain_value_is_refused() {
    let mut f = json(DOC);
    assert!(
        f.set(&key(Some("version/x"), "k"), &Value::Integer(1))
            .is_err()
    );
    assert!(f.get(&key(Some("version"), "k")).is_err());
    assert!(f.unset(&key(Some("version/x"), "k")).is_err());
    assert!(
        f.set(&key(Some("list/9"), "id"), &Value::Integer(1))
            .is_err()
    );
}

#[test]
fn a_duplicate_key_is_refused_naming_both_lines_and_the_file_still_renders() {
    let text = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"a\": 3\n}";
    let mut f = json(text);
    assert_eq!(f.render(), text);
    let err = f.set(&key(None, "a"), &Value::Integer(9)).unwrap_err();
    assert_eq!((err.line, err.also), (Some(2), Some(4)));
    assert_eq!(f.render(), text);
}

#[test]
fn a_broken_file_is_refused_with_its_name_and_line() {
    let err = open(Format::Json, "Config.json", "{\n  \"a\": 1,\n  \"b\" 2\n}")
        .err()
        .unwrap();
    assert_eq!(err.to_string(), "Config.json:3: expected `:` after the key");
}

#[test]
fn a_type_change_rewrites_the_value() {
    let mut f = json("{\"a\": \"5\"}");
    f.set(&key(None, "a"), &Value::Integer(5)).unwrap();
    assert_eq!(f.render(), "{\"a\": 5}");
}

#[test]
fn an_object_pushed_on_a_list_gets_its_members_set_by_key() {
    let mut f = open(
        Format::Json,
        "c.json",
        "{\n  \"pads\": [\n    {\n      \"id\": \"a\"\n    }\n  ]\n}\n",
    )
    .unwrap();

    f.push_object("pads").unwrap();
    f.set(
        &NativeKey::new("c.json", Some("pads/1"), "id"),
        &Value::String("b".into()),
    )
    .unwrap();
    f.set(
        &NativeKey::new("c.json", Some("pads/1/motion"), "enable_motion"),
        &Value::Boolean(true),
    )
    .unwrap();

    assert_eq!(
        f.render(),
        "{\n  \"pads\": [\n    {\n      \"id\": \"a\"\n    },\n    {\n      \"id\": \"b\",\n      \"motion\": {\n        \"enable_motion\": true\n      }\n    }\n  ]\n}\n"
    );
}

fn items(list: &[&str]) -> Vec<String> {
    list.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn a_list_of_strings_is_added_as_a_member_and_the_others_stay() {
    let mut f = json("{\"A.xml\": [\"CUSA00001\"]}");
    f.set_list(&key(None, "B.xml"), &items(&["CUSA00207", "CUSA03173"]))
        .unwrap();
    assert_eq!(
        f.render(),
        "{\"A.xml\": [\"CUSA00001\"], \"B.xml\": [\"CUSA00207\", \"CUSA03173\"]}"
    );

    let mut spread = json("{\n  \"A.xml\": [\n    \"CUSA00001\"\n  ]\n}\n");
    spread
        .set_list(&key(None, "B.xml"), &items(&["X"]))
        .unwrap();
    assert_eq!(
        spread.render(),
        "{\n  \"A.xml\": [\n    \"CUSA00001\"\n  ],\n  \"B.xml\": [\"X\"]\n}\n"
    );
}

#[test]
fn a_list_that_holds_the_items_already_changes_no_byte_and_another_is_replaced() {
    let text = "{\"A.xml\":[ \"X\" ,\"Y\"], \"B\": 1}";
    let mut same = json(text);
    same.set_list(&key(None, "A.xml"), &items(&["X", "Y"]))
        .unwrap();
    assert_eq!(same.render(), text);

    let mut other = json(text);
    other
        .set_list(&key(None, "A.xml"), &items(&["Y", "Z"]))
        .unwrap();
    assert_eq!(other.render(), "{\"A.xml\":[\"Y\", \"Z\"], \"B\": 1}");

    let mut empty = json(text);
    empty.set_list(&key(None, "A.xml"), &[]).unwrap();
    assert_eq!(empty.render(), "{\"A.xml\":[], \"B\": 1}");
}

#[test]
fn a_list_does_not_replace_a_value_that_is_not_a_list() {
    let mut f = json("{\"A.xml\": \"CUSA00001\"}");
    let err = f.set_list(&key(None, "A.xml"), &items(&["X"])).unwrap_err();
    assert!(err.to_string().contains("not a list"), "{err}");
    assert_eq!(f.render(), "{\"A.xml\": \"CUSA00001\"}");
}
