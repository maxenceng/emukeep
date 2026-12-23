//! Golden edits on the hand-written quirk files: CRLF, BOM, no final newline, odd spacing,
//! `@Variant`, `\default`, nesting.

mod support;

use emukeep_core::adapters::codec::{Format, open};
use emukeep_core::intent::{NativeKey, Value};
use support::edits::{run, set, text, unset};

#[test]
fn quirky_files_keep_their_quirks_through_an_edit() {
    let cases = [
        // A variant that already holds the number, with its default flag already false: no change.
        set(
            "quirks/qt-variants.ini",
            Some("Core"),
            "cpu_clock_percentage",
            Value::Integer(100),
            "cpu_clock_percentage\\default=false\n",
            "cpu_clock_percentage\\default=false\n",
        ),
        set(
            "quirks/qt-variants.ini",
            Some("Core"),
            "gdbstub_port",
            Value::Integer(5000),
            "gdbstub_port=@Variant(\\0\\0\\0\\x84\\0\\0\\0\\0\\0\\0`q)\ngdbstub_port\\default=true",
            "gdbstub_port=5000\ngdbstub_port\\default=false",
        ),
        set(
            "quirks/qt-variants.ini",
            Some("Controls"),
            "profiles\\1\\button_a",
            text("button:2,engine:sdl"),
            "button_a=\"button:1,engine:sdl,guid:03008fe54c050000cc09000000006800,port:0\"",
            "button_a=\"button:2,engine:sdl\"",
        ),
        set(
            "quirks/qt-variants.ini",
            Some("Reverse"),
            "y",
            Value::Integer(3),
            "Paths\\gamedirs\\size=0\n",
            "Paths\\gamedirs\\size=0\ny\\default=false\ny=3\n",
        ),
        set(
            "quirks/qt-crlf-bom.ini",
            Some("Audio"),
            "volume",
            Value::Integer(50),
            "volume=100\r\n",
            "volume=50\r\n",
        ),
        unset(
            "quirks/qt-crlf-bom.ini",
            Some("Audio"),
            "output",
            "output=Auto\r\noutput\\default=true\r\n",
            "",
        ),
        set(
            "quirks/crlf.ini",
            Some("Video"),
            "Backend",
            text("OpenGL"),
            "Backend = Vulkan",
            "Backend = OpenGL",
        ),
        set(
            "quirks/crlf.ini",
            Some("Video"),
            "Vsync",
            Value::Boolean(true),
            "Backend = Vulkan\r\n",
            "Backend = Vulkan\r\nVsync = true\r\n",
        ),
        set(
            "quirks/bom-no-final-newline.ini",
            Some("Paths"),
            "Cache",
            text("/path/to/cache"),
            "Games = /path/to/games",
            "Games = /path/to/games\nCache = /path/to/cache",
        ),
        set(
            "quirks/odd-spacing.ini",
            Some("A"),
            "key2",
            Value::Integer(7),
            "key2 =value2",
            "key2 =7",
        ),
        set(
            "quirks/odd-spacing.ini",
            Some("A"),
            "trailing",
            text("x"),
            "trailing  =  space   ",
            "trailing  =  x   ",
        ),
        unset(
            "quirks/odd-spacing.ini",
            Some("B"),
            "key",
            "key=other\n",
            "",
        ),
        set(
            "quirks/retroarch-quoting.cfg",
            None,
            "unquoted_key",
            Value::Integer(6),
            "unquoted_key = 5",
            "unquoted_key = 6",
        ),
        set(
            "quirks/retroarch-quoting.cfg",
            None,
            "last_key",
            text("changed"),
            "\"no newline at the end\"",
            "\"changed\"",
        ),
        set(
            "quirks/retroarch-quoting.cfg",
            None,
            "new_key",
            text("v"),
            "last_key = \"no newline at the end\"",
            "last_key = \"no newline at the end\"\nnew_key = \"v\"",
        ),
        set(
            "quirks/compact.json",
            Some("b/c/2"),
            "d",
            text("x"),
            "\"d\":\"e\"",
            "\"d\":\"x\"",
        ),
        set(
            "quirks/compact.json",
            None,
            "h",
            Value::Integer(1),
            "\"f\":\"g\"}",
            "\"f\":\"g\",\"h\":1}",
        ),
        set(
            "quirks/nested.json",
            Some("entries/1"),
            "tag",
            text("z"),
            "\"tag\": \"b\"",
            "\"tag\": \"z\"",
        ),
        set(
            "quirks/nested.json",
            Some("graphics"),
            "scale",
            Value::Integer(2),
            "\"scale\": 1.5",
            "\"scale\": 2",
        ),
        set(
            "quirks/trailing-comma.json",
            Some("b"),
            "d",
            Value::Integer(3),
            "\"c\": 2,\n",
            "\"c\": 2,\n    \"d\": 3,\n",
        ),
        set(
            "quirks/crlf-bom.json",
            None,
            "version",
            Value::Integer(2),
            "\"version\": 1,",
            "\"version\": 2,",
        ),
        set(
            "quirks/lists.yml",
            Some("games/1"),
            "name",
            text("Game C"),
            "name: 'Game B'",
            "name: 'Game C'",
        ),
        set(
            "quirks/lists.yml",
            None,
            "url",
            text("http://example.org"),
            "url: http://example.com:8080/path # comment",
            "url: http://example.org # comment",
        ),
        set(
            "quirks/indent4.yml",
            Some("Core/Nested"),
            "New",
            Value::Boolean(false),
            "        Other: 1.5\n",
            "        Other: 1.5\n        New: false\n",
        ),
        set(
            "quirks/indent4.yml",
            Some("Video"),
            "Renderer",
            text("OpenGL"),
            "Renderer:    Vulkan",
            "Renderer:    OpenGL",
        ),
        set(
            "quirks/no-final-newline.yml",
            Some("a"),
            "d",
            Value::Integer(4),
            "c: two",
            "c: two\n  d: 4",
        ),
        set(
            "quirks/dotted.toml",
            Some("table"),
            "key",
            text("new"),
            "key = \"value\"   # trailing",
            "key = \"new\"   # trailing",
        ),
        set(
            "quirks/dotted.toml",
            Some("table"),
            "added",
            Value::Integer(1),
            "other_key=2\r\n",
            "other_key=2\r\nadded=1\r\n",
        ),
        set(
            "quirks/dotted.toml",
            None,
            "added",
            Value::Integer(1),
            "text = '''\r\nmulti\r\nline'''\r\n",
            "text = '''\r\nmulti\r\nline'''\r\nadded = 1\r\n",
        ),
        unset(
            "quirks/dotted.toml",
            Some("table"),
            "other_key",
            "other_key=2\r\n",
            "",
        ),
        set(
            "quirks/entities.xml",
            Some("settings/nested/deep"),
            "deeper",
            Value::Integer(2),
            ">1</deeper>",
            ">2</deeper>",
        ),
        set(
            "quirks/entities.xml",
            Some("settings/nested/deep/deeper"),
            "@key",
            text("w"),
            "key=\"v\"",
            "key=\"w\"",
        ),
        set(
            "quirks/entities.xml",
            Some("settings"),
            "@mode",
            text("slow"),
            "mode='fast'",
            "mode='slow'",
        ),
        set(
            "quirks/crlf-bom.xml",
            Some("content/b"),
            "d",
            Value::Integer(1),
            "\t\t<c>true</c>\r\n",
            "\t\t<c>true</c>\r\n\t\t<d>1</d>\r\n",
        ),
    ];
    for case in &cases {
        run(case);
    }
}

/// The byte order mark sits on the first line, so removing or adding a line there must step
/// over it rather than take it along.
#[test]
fn a_bom_survives_edits_to_the_first_line() {
    let key = |k: &str| NativeKey::new("f", None, k);
    let unsets = [
        (Format::Ini, "\u{feff}a = 1\nb = 2\n", "\u{feff}b = 2\n"),
        (Format::QtIni, "\u{feff}a=1\nb=2\n", "\u{feff}b=2\n"),
        (
            Format::RetroArchCfg,
            "\u{feff}a = \"1\"\nb = \"2\"\n",
            "\u{feff}b = \"2\"\n",
        ),
        (Format::Yaml, "\u{feff}a: 1\nb: 2\n", "\u{feff}b: 2\n"),
        (Format::Toml, "\u{feff}a = 1\nb = 2\n", "\u{feff}b = 2\n"),
    ];
    for (format, before, after) in unsets {
        let mut codec = open(format, "f", before).unwrap();
        codec.unset(&key("a")).unwrap();
        assert_eq!(codec.render(), after, "{format:?}");
    }

    let xml = "\u{feff}<a>1</a>\n<b>2</b>\n";
    let mut codec = open(Format::Xml, "f", &format!("<r>{xml}</r>\n")).unwrap();
    let in_r = NativeKey::new("f", Some("r"), "a");
    codec.unset(&in_r).unwrap();
    assert!(!codec.render().contains("<a>"), "{:?}", codec.render());

    // Qt writes `key\default` before its key in this section, so the pin lands on line 1.
    let mut codec = open(Format::QtIni, "f", "\u{feff}k=1\nb\\default=false\nb=2\n").unwrap();
    codec.set(&key("k"), &Value::Integer(2)).unwrap();
    assert!(
        codec.render().starts_with('\u{feff}'),
        "{:?}",
        codec.render()
    );
}

#[test]
fn a_whole_float_already_holds_the_integer_it_equals() {
    let cases = [
        (Format::Ini, "[S]\nx = 1.0\n", Some("S")),
        (Format::Json, "{\"x\": 1.0}\n", None),
        (Format::Yaml, "x: 1.0\n", None),
    ];
    for (format, text, section) in cases {
        let mut codec = open(format, "f", text).unwrap();
        codec
            .set(&NativeKey::new("f", section, "x"), &Value::Integer(1))
            .unwrap();
        assert_eq!(codec.render(), text, "{format:?}");
    }
}

#[test]
fn yaml_double_quoted_escapes_read_as_the_characters_they_stand_for() {
    let text = "name: \"caf\\u00e9 \\x41 \\U0001F600\"\n";
    let mut codec = open(Format::Yaml, "f", text).unwrap();
    let key = NativeKey::new("f", None, "name");
    let held = Value::String("café A \u{1F600}".into());
    assert_eq!(codec.get(&key).unwrap(), Some(held.clone()));
    codec.set(&key, &held).unwrap();
    assert_eq!(codec.render(), text);
}

#[test]
fn a_qt_value_the_emulator_marked_as_its_default_is_hidden_from_a_read_but_not_from_its_save() {
    // Azahar and Eden save a value equal to their default with `key\default=true`: Qt then reads
    // the default instead, so `get` sees nothing, but the build that saved it holds that value.
    let codec = open(
        Format::QtIni,
        "f",
        "[Renderer]\nframe_limit=100\nframe_limit\\default=true\nspeed=@Variant(\\0\\0\\0\\x81\\0\\0\\0\\0\\0\\0\\0\\x64)\nspeed\\default=true\nscale=2\nscale\\default=false\n",
    )
    .unwrap();
    let key = |name: &str| NativeKey::new("f", Some("Renderer"), name);

    assert_eq!(codec.get(&key("frame_limit")).unwrap(), None);
    assert_eq!(
        codec.get_saved(&key("frame_limit")).unwrap(),
        (Some(Value::Integer(100)), true)
    );
    assert_eq!(
        codec.get_saved(&key("speed")).unwrap(),
        (Some(Value::Integer(100)), true)
    );
    assert_eq!(
        codec.get_saved(&key("scale")).unwrap(),
        (Some(Value::Integer(2)), false)
    );
    assert_eq!(codec.get_saved(&key("absent")).unwrap(), (None, false));
}
