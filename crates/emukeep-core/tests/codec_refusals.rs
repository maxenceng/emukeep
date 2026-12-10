//! What a codec refuses: a file that does not parse, a key written twice, a plain value where
//! the file holds a container, a path through a plain value. A refusal renders nothing and
//! leaves the file as it was.

use emukeep_core::adapters::codec::{Format, open};
use emukeep_core::intent::{NativeKey, Value};

#[test]
fn a_file_that_does_not_parse_is_refused_naming_the_file_and_line() {
    let cases: [(Format, &str, usize); 6] = [
        (Format::Json, "{\n  \"a\": 1,\n  \"b\": }\n", 3),
        (Format::Yaml, "a: 1\nb: [1, 2]\n", 2),
        (Format::Toml, "a = 1\nb = \n", 2),
        (Format::Xml, "<a>\n<b>\n</a>\n", 3),
        (Format::QtIni, "[A]\nok=1\nbroken line\n", 3),
        (Format::Ini, "[A]\nok=1\n[B\n", 3),
    ];
    for (format, text, line) in cases {
        let err = open(format, "the-file", text).err().unwrap();
        assert_eq!(
            (err.file.as_str(), err.line),
            ("the-file", Some(line)),
            "{format:?}"
        );
        assert!(
            err.to_string().starts_with(&format!("the-file:{line}: ")),
            "{err}"
        );
    }
}

#[test]
fn a_key_twice_is_refused_naming_both_lines_while_the_file_still_round_trips() {
    let cases: [(Format, &str, Option<&str>, usize, usize); 6] = [
        (Format::Ini, "[A]\nk = 1\nj = 2\nk = 3\n", Some("A"), 2, 4),
        (
            Format::QtIni,
            "[A]\nk=1\nk\\default=true\nk=3\n",
            Some("A"),
            2,
            4,
        ),
        (
            Format::RetroArchCfg,
            "k = \"1\"\nj = \"2\"\nk = \"3\"\n",
            None,
            1,
            3,
        ),
        (Format::Json, "{\n  \"k\": 1,\n  \"k\": 2\n}", None, 2, 3),
        (Format::Yaml, "k: 1\nj: 2\nk: 3\n", None, 1, 3),
        (
            Format::Xml,
            "<a>\n<k>1</k>\n<k>2</k>\n</a>\n",
            Some("a"),
            2,
            3,
        ),
    ];
    for (format, text, section, first, second) in cases {
        let mut codec = open(format, "f", text).unwrap();
        assert!(codec.render() == text, "{format:?} round-trips");
        let key = NativeKey::new("f", section, "k");
        for err in [
            codec.set(&key, &Value::Integer(9)).unwrap_err(),
            codec.unset(&key).unwrap_err(),
        ] {
            assert_eq!(
                (err.line, err.also),
                (Some(first), Some(second)),
                "{format:?}: {err}"
            );
        }
        assert!(
            codec.render() == text,
            "{format:?} is untouched after the refusal"
        );
    }
}

#[test]
fn a_plain_value_is_refused_where_the_file_holds_a_table_object_or_array() {
    let cases: [(Format, &str, Option<&str>, &str); 5] = [
        (Format::Json, "{\"o\": {\"a\": 1}, \"l\": [1]}", None, "o"),
        (Format::Yaml, "o:\n  a: 1\nl:\n  - 1\n", None, "l"),
        (Format::Toml, "[t]\na = 1\n", None, "t"),
        (Format::Toml, "l = [1, 2]\n", None, "l"),
        (Format::Xml, "<r><o><a>1</a></o></r>", Some("r"), "o"),
    ];
    for (format, text, section, key) in cases {
        let mut codec = open(format, "f", text).unwrap();
        let err = codec
            .set(&NativeKey::new("f", section, key), &Value::Integer(1))
            .unwrap_err();
        assert!(err.line.is_some(), "{format:?}: {err}");
        assert!(codec.render() == text);
    }
}

#[test]
fn a_path_through_a_plain_value_is_refused() {
    let cases: [(Format, &str, &str); 3] = [
        (Format::Json, "{\"a\": 1}", "a/b"),
        (Format::Yaml, "a: 1\n", "a/b"),
        (Format::Toml, "a = 1\n", "a/b"),
    ];
    for (format, text, section) in cases {
        let mut codec = open(format, "f", text).unwrap();
        let key = NativeKey::new("f", Some(section), "k");
        assert!(codec.set(&key, &Value::Integer(1)).is_err(), "{format:?}");
        assert!(codec.render() == text);
    }
}
