use super::*;
use crate::adapters::codec::{Format, open};

fn key(section: Option<&str>, key: &str) -> NativeKey {
    NativeKey::new("config.yml", section, key)
}

fn yaml(text: &str) -> Box<dyn Codec> {
    open(Format::Yaml, "config.yml", text).unwrap()
}

const DOC: &str = "# RPCS3\r\nCore:\r\n  PPU Decoder: Recompiler (LLVM) # fast\r\n  Preferred SPU Threads: 0\r\n  Enable: true\r\n\r\nVideo:\r\n  Renderer: Vulkan\r\n  Resolution: 1280x720\r\n  Vulkan:\r\n    Adapter: \"\"\r\n    Name: 'a b'\r\n";

#[test]
fn an_unedited_file_renders_untouched() {
    for text in [
        DOC,
        "",
        "---\na: 1",
        "\u{feff}a: 1\n\n# end\n",
        "- a\n- b: 1\n  c: 2\n",
        "k: |\n  raw\n  text\nz: 1\n",
    ] {
        assert_eq!(yaml(text).render(), text);
    }
}

#[test]
fn values_are_read_with_their_type() {
    let f = yaml(DOC);
    assert_eq!(
        f.get(&key(Some("Core"), "PPU Decoder")).unwrap(),
        Some(Value::String("Recompiler (LLVM)".into()))
    );
    assert_eq!(
        f.get(&key(Some("Core"), "Preferred SPU Threads")).unwrap(),
        Some(Value::Integer(0))
    );
    assert_eq!(
        f.get(&key(Some("Core"), "Enable")).unwrap(),
        Some(Value::Boolean(true))
    );
    assert_eq!(
        f.get(&key(Some("Video/Vulkan"), "Name")).unwrap(),
        Some(Value::String("a b".into()))
    );
    assert_eq!(f.get(&key(Some("Video"), "Nope")).unwrap(), None);
    assert_eq!(f.get(&key(Some("Nope/Deeper"), "k")).unwrap(), None);
}

#[test]
fn list_items_are_reached_by_number() {
    let f = yaml("games:\n  - name: a\n    id: 1\n  - name: b\n");
    assert_eq!(
        f.get(&key(Some("games/1"), "name")).unwrap(),
        Some(Value::String("b".into()))
    );
    assert_eq!(
        f.get(&key(Some("games/0"), "id")).unwrap(),
        Some(Value::Integer(1))
    );
}

#[test]
fn setting_changes_only_the_value_bytes() {
    let mut f = yaml(DOC);
    f.set(
        &key(Some("Core"), "PPU Decoder"),
        &Value::String("Interpreter".into()),
    )
    .unwrap();
    assert_eq!(f.render(), DOC.replace("Recompiler (LLVM)", "Interpreter"));
}

#[test]
fn a_held_value_changes_nothing() {
    let mut f = yaml(DOC);
    f.set(&key(Some("Core"), "Enable"), &Value::Boolean(true))
        .unwrap();
    f.set(
        &key(Some("Core"), "Preferred SPU Threads"),
        &Value::Integer(0),
    )
    .unwrap();
    f.set(
        &key(Some("Video/Vulkan"), "Name"),
        &Value::String("a b".into()),
    )
    .unwrap();
    assert_eq!(f.render(), DOC);
}

#[test]
fn a_string_that_looks_like_a_number_is_quoted_so_it_stays_a_string() {
    let mut f = yaml("a: 5\n");
    f.set(&key(None, "a"), &Value::String("5".into())).unwrap();
    assert_eq!(f.render(), "a: \"5\"\n");
}

#[test]
fn quoted_values_keep_their_quotes() {
    let mut f = yaml("a: 'x'\nb: \"y\"\n");
    f.set(&key(None, "a"), &Value::String("it's".into()))
        .unwrap();
    f.set(&key(None, "b"), &Value::String("z".into())).unwrap();
    assert_eq!(f.render(), "a: 'it''s'\nb: \"z\"\n");
}

#[test]
fn a_key_without_a_value_takes_one() {
    let mut f = yaml("a:\nb: 1\n");
    f.set(&key(None, "a"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "a: 2\nb: 1\n");
}

#[test]
fn a_missing_key_goes_at_the_end_of_its_mapping_indented_like_its_neighbours() {
    let mut f = yaml(DOC);
    f.set(&key(Some("Video"), "Frame limit"), &Value::Integer(60))
        .unwrap();
    assert_eq!(
        f.render(),
        DOC.replace(
            "    Name: 'a b'\r\n",
            "    Name: 'a b'\r\n  Frame limit: 60\r\n"
        )
    );
}

#[test]
fn a_missing_key_in_a_nested_mapping_and_at_the_top() {
    let mut f = yaml("a:\n    b:\n        c: 1\n    d:    2\nz: 3\n");
    f.set(&key(Some("a/b"), "e"), &Value::Boolean(true))
        .unwrap();
    f.set(&key(Some("a"), "f"), &Value::Integer(4)).unwrap();
    f.set(&key(None, "y"), &Value::Integer(5)).unwrap();
    assert_eq!(
        f.render(),
        "a:\n    b:\n        c: 1\n        e: true\n    d:    2\n    f:    4\nz: 3\ny: 5\n"
    );
}

#[test]
fn a_key_added_to_a_file_without_a_final_newline_keeps_it_that_way() {
    let mut f = yaml("a: 1");
    f.set(&key(None, "b"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "a: 1\nb: 2");
}

#[test]
fn a_key_added_to_an_empty_file() {
    let mut f = yaml("");
    f.set(&key(None, "b"), &Value::Integer(2)).unwrap();
    assert_eq!(f.render(), "b: 2\n");
}

#[test]
fn a_missing_section_is_created_below_the_last_one_with_the_files_indentation() {
    let mut f = yaml("a:\n    b: 1\n");
    f.set(
        &key(Some("x/y"), "k"),
        &Value::String("needs: quoting".into()),
    )
    .unwrap();
    assert_eq!(
        f.render(),
        "a:\n    b: 1\nx:\n    y:\n        k: \"needs: quoting\"\n"
    );
}

#[test]
fn a_section_can_be_created_below_a_key_with_no_value() {
    let mut f = yaml("a:\n  b: 1\nz:\ny: 1\n");
    f.set(&key(Some("z/q"), "k"), &Value::Integer(1)).unwrap();
    assert_eq!(f.render(), "a:\n  b: 1\nz:\n  q:\n    k: 1\ny: 1\n");
}

#[test]
fn unsetting_removes_the_entry_and_everything_nested_under_it_but_nothing_else() {
    let mut f = yaml(DOC);
    f.unset(&key(Some("Core"), "Enable")).unwrap();
    assert_eq!(f.render(), DOC.replace("  Enable: true\r\n", ""));
    let mut g = yaml(DOC);
    g.unset(&key(Some("Video"), "Vulkan")).unwrap();
    assert_eq!(
        g.render(),
        DOC.replace("  Vulkan:\r\n    Adapter: \"\"\r\n    Name: 'a b'\r\n", "")
    );
}

#[test]
fn unsetting_an_absent_key_changes_nothing() {
    let mut f = yaml(DOC);
    f.unset(&key(Some("Core"), "Zz")).unwrap();
    f.unset(&key(Some("Nope/x"), "Zz")).unwrap();
    assert_eq!(f.render(), DOC);
}

#[test]
fn a_whole_list_item_can_be_unset_by_number() {
    let mut f = yaml("l:\n  - a\n  - b\n  - c\n");
    f.unset(&key(Some("l"), "1")).unwrap();
    assert_eq!(f.render(), "l:\n  - a\n  - c\n");
}

#[test]
fn the_first_key_of_a_list_item_is_not_removed_on_its_own() {
    let mut f = yaml("l:\n  - a: 1\n    b: 2\n");
    assert!(f.unset(&key(Some("l/0"), "a")).is_err());
    f.unset(&key(Some("l/0"), "b")).unwrap();
    assert_eq!(f.render(), "l:\n  - a: 1\n");
}

#[test]
fn a_plain_value_will_not_replace_a_mapping_list_or_text_block() {
    let text = "m:\n  a: 1\nl:\n  - 1\ne: []\nt: |\n  x\n";
    let mut f = yaml(text);
    for k in ["m", "l", "e", "t"] {
        assert!(
            f.set(&key(None, k), &Value::Integer(1))
                .unwrap_err()
                .line
                .is_some(),
            "{k}"
        );
    }
    assert_eq!(f.render(), text);
}

#[test]
fn a_path_through_a_plain_value_is_refused() {
    let mut f = yaml("a: 1\n");
    assert!(f.set(&key(Some("a"), "k"), &Value::Integer(1)).is_err());
    assert!(f.get(&key(Some("a/b"), "k")).is_err());
}

#[test]
fn a_key_twice_is_refused_naming_both_lines_and_the_file_still_renders() {
    let text = "a:\n  k: 1\n  j: 2\n  k: 3\n";
    let mut f = yaml(text);
    assert_eq!(f.render(), text);
    let err = f.set(&key(Some("a"), "k"), &Value::Integer(9)).unwrap_err();
    assert_eq!((err.line, err.also), (Some(2), Some(4)));
    assert!(f.unset(&key(Some("a"), "k")).is_err());
    assert_eq!(f.render(), text);
}

#[test]
fn flow_style_is_refused_with_the_line_at_open() {
    let err = open(Format::Yaml, "config.yml", "a: 1\nb: {x: 1}\n")
        .err()
        .unwrap();
    assert_eq!(
        err.to_string(),
        "config.yml:2: flow collections (`[...]`, `{...}`) are not supported; write the entries as a block"
    );
}
