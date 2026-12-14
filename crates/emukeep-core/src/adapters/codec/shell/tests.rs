use super::*;
use crate::adapters::codec::{Format, open};

fn key(name: &str) -> NativeKey {
    NativeKey::new("settings.sh", None, name)
}

fn sh(text: &str) -> Box<dyn Codec> {
    open(Format::Shell, "settings.sh", text).unwrap()
}

#[test]
fn a_value_is_read_unquoted_double_quoted_or_single_quoted() {
    let f = sh("a=1080P\nb=\"1080P\"\nc='1080P'\n");

    for name in ["a", "b", "c"] {
        assert_eq!(
            f.get(&key(name)).unwrap(),
            Some(Value::String("1080P".into())),
            "{name}"
        );
    }
}

fn text(name: &str, f: &dyn Codec) -> Option<Value> {
    f.get(&key(name)).unwrap()
}

#[test]
fn a_file_with_every_quirk_renders_untouched() {
    let text = "\u{feff}#!/usr/bin/env bash\r\n\r\n  indented=1\t# note\r\na=\r\nb=\"x y\"   # note\r\nc='it\"s'\r\nd=a\\ b\r\nlast=1";
    assert_eq!(sh(text).render(), text);
}

#[test]
fn a_value_is_read_as_the_shell_reads_it() {
    let f = sh(
        "empty=\nfalse_q=\"false\"\nnum=5\nnull=null\nspace=\"a b\"\nescapes=\"a \\\"b\\\" \\$c \\n\"\nsingle='a\\b'\nbare=a\\ b\nnote=x # not part of it\n",
    );

    assert_eq!(text("empty", &*f), Some(Value::String(String::new())));
    assert_eq!(text("false_q", &*f), Some(Value::Boolean(false)));
    assert_eq!(text("num", &*f), Some(Value::Integer(5)));
    assert_eq!(text("null", &*f), Some(Value::String("null".into())));
    assert_eq!(text("space", &*f), Some(Value::String("a b".into())));
    assert_eq!(
        text("escapes", &*f),
        Some(Value::String("a \"b\" $c \\n".into()))
    );
    assert_eq!(text("single", &*f), Some(Value::String("a\\b".into())));
    assert_eq!(text("bare", &*f), Some(Value::String("a b".into())));
    assert_eq!(text("note", &*f), Some(Value::String("x".into())));
    assert_eq!(text("absent", &*f), None);
}

#[test]
fn a_changed_value_keeps_the_quotes_and_the_rest_of_the_line() {
    let mut f = sh("a=false # why\nb=\"1080P\"\nc='x'\nd=1\n");

    f.set(&key("a"), &Value::Boolean(true)).unwrap();
    f.set(&key("b"), &Value::String("1440P".into())).unwrap();
    f.set(&key("c"), &Value::String("y z".into())).unwrap();
    f.set(&key("d"), &Value::String("two words".into()))
        .unwrap();

    assert_eq!(
        f.render(),
        "a=true # why\nb=\"1440P\"\nc='y z'\nd=\"two words\"\n"
    );
}

#[test]
fn a_value_already_held_changes_no_bytes() {
    let original = "a=false\nb=\"false\"\nc='3'\n";
    let mut f = sh(original);

    f.set(&key("a"), &Value::Boolean(false)).unwrap();
    f.set(&key("b"), &Value::Boolean(false)).unwrap();
    f.set(&key("c"), &Value::Integer(3)).unwrap();

    assert_eq!(f.render(), original);
}

#[test]
fn a_new_value_is_added_at_the_end_in_the_files_line_ending() {
    for (before, after) in [
        ("a=1\n", "a=1\nb=true\n"),
        ("a=1", "a=1\nb=true\n"),
        ("a=1\r\n", "a=1\r\nb=true\r\n"),
        ("", "b=true\n"),
    ] {
        let mut f = sh(before);

        f.set(&key("b"), &Value::Boolean(true)).unwrap();

        assert_eq!(f.render(), after, "{before:?}");
    }
}

#[test]
fn a_string_that_needs_quotes_is_quoted_when_added() {
    let mut f = sh("");

    f.set(&key("a"), &Value::String("it's $HOME".into()))
        .unwrap();
    f.set(&key("b"), &Value::String(String::new())).unwrap();

    assert_eq!(f.render(), "a=\"it's \\$HOME\"\nb=\"\"\n");
    assert_eq!(text("a", &*f), Some(Value::String("it's $HOME".into())));
}

#[test]
fn unsetting_removes_the_line_and_nothing_else() {
    let mut f = sh("\u{feff}a=1\r\nb=2\r\nc=3\r\n");

    f.unset(&key("a")).unwrap();
    f.unset(&key("c")).unwrap();
    f.unset(&key("absent")).unwrap();

    assert_eq!(f.render(), "\u{feff}b=2\r\n");
}

#[test]
fn what_is_not_an_assignment_is_refused_with_its_line() {
    for (file, line) in [
        ("a=1\nsource other.sh\n", 2),
        ("a=1\nexport b=2\n", 2),
        ("a =1\n", 1),
        ("a=1\nb=\"open\n", 2),
        ("a=1\nb='open\n", 2),
        ("a=1 b=2\n", 1),
        ("a=b; rm c\n", 1),
        ("a=$(date)\n", 1),
        ("a=1\n\n=2\n", 3),
        ("a=1\nb=x\\\nc=2\n", 2),
        ("b=x\\\r\nc=2\r\n", 1),
    ] {
        let err = open(Format::Shell, "settings.sh", file)
            .err()
            .unwrap_or_else(|| panic!("{file:?} is accepted"));

        assert_eq!(err.line, Some(line), "{file:?}: {err}");
    }
}

#[test]
fn a_name_assigned_twice_is_refused_when_asked_for() {
    let f = sh("a=1\nb=2\na=3\n");

    let err = f.get(&key("a")).unwrap_err();

    assert_eq!((err.line, err.also), (Some(1), Some(3)));
    assert_eq!(text("b", &*f), Some(Value::Integer(2)));
}

#[test]
fn a_key_with_a_section_is_refused() {
    let mut f = sh("a=1\n");
    let sectioned = NativeKey::new("settings.sh", Some("S"), "a");

    assert!(f.get(&sectioned).is_err());
    assert!(f.set(&sectioned, &Value::Integer(2)).is_err());
    assert!(f.unset(&sectioned).is_err());
}

#[test]
fn a_value_over_several_lines_is_not_written() {
    let mut f = sh("a=1\n");

    let err = f.set(&key("a"), &Value::String("x\ny".into())).unwrap_err();

    assert!(err.message.contains("several lines"), "{err}");
    assert_eq!(f.render(), "a=1\n");
}

#[test]
fn a_word_the_shell_expands_is_neither_read_nor_rewritten_but_the_rest_of_the_file_is() {
    let file = "a=1\nhome=$HOME/x\nq=\"$HOME/x\"\nsub=\"`date`\"\ntilde=~/x\npath=/a:~/b\n";
    for (name, line) in [("home", 2), ("q", 3), ("sub", 4), ("tilde", 5), ("path", 6)] {
        let mut f = sh(file);

        let read = f.get(&key(name)).unwrap_err();
        let written = f
            .set(&key(name), &Value::String("$HOME/x".into()))
            .unwrap_err();

        assert_eq!(
            (read.line, written.line),
            (Some(line), Some(line)),
            "{name}"
        );
        assert!(read.message.contains("expanded"), "{read}");
        assert_eq!(f.render(), file, "{name}");
        assert_eq!(text("a", &*f), Some(Value::Integer(1)));
    }
}

#[test]
fn a_word_that_only_looks_like_an_expansion_is_read_as_written() {
    let f = sh("single='$HOME'\nescaped=\"\\$HOME\"\nbare=a\\$b\nmid=a~b\n");

    assert_eq!(text("single", &*f), Some(Value::String("$HOME".into())));
    assert_eq!(text("escaped", &*f), Some(Value::String("$HOME".into())));
    assert_eq!(text("bare", &*f), Some(Value::String("a$b".into())));
    assert_eq!(text("mid", &*f), Some(Value::String("a~b".into())));
}

#[test]
fn a_word_the_shell_expands_may_still_be_unset() {
    let mut f = sh("a=1\nhome=$HOME/x\n");

    f.unset(&key("home")).unwrap();

    assert_eq!(f.render(), "a=1\n");
}
