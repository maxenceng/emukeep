use super::*;

const SCHEME: VersionScheme = VersionScheme::Dotted;

fn v(text: &str) -> Version {
    SCHEME.parse(text).expect("a version")
}

fn key() -> NativeKey {
    NativeKey::new("qt-config.ini", Some("Renderer"), "scale")
}

const SCALE: &str = r#"
[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
until = "2.0"
values = { low = 0, high = 1 }

[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
from = "2.0"
until = "3.0"
values = { low = 0, mid = 1, high = 2 }
"#;

fn scale() -> VersionTables {
    VersionTables::parse(SCHEME, SCALE).expect("valid tables")
}

fn found<'a>(tables: &'a VersionTables, version: &str) -> &'a EnumTable {
    match tables.enum_table(&key(), &v(version)) {
        Lookup::Found(table) => table,
        other => panic!("{version}: {other:?}"),
    }
}

#[test]
fn the_table_whose_range_holds_the_version_is_found_on_both_sides_of_a_boundary() {
    let tables = scale();
    assert_eq!(found(&tables, "1.9.9").values.len(), 2);
    assert_eq!(
        found(&tables, "2.0").values.len(),
        3,
        "the boundary is the new range's"
    );
    assert_eq!(found(&tables, "2.0").values["mid"], Value::Integer(1));
    assert_eq!(found(&tables, "0.1").values["high"], Value::Integer(1));
}

#[test]
fn a_version_newer_than_every_range_is_unknown() {
    let tables = scale();
    assert_eq!(
        tables.enum_table(&key(), &v("3.0")),
        Lookup::Unknown,
        "the last range ends before it"
    );
    assert_eq!(tables.enum_table(&key(), &v("9")), Lookup::Unknown);
}

#[test]
fn a_key_no_table_is_about_is_not_tabled_whatever_the_version() {
    let other = NativeKey::new("qt-config.ini", Some("Renderer"), "other");
    assert_eq!(scale().enum_table(&other, &v("2.0")), Lookup::NotTabled);
}

fn refused(text: &str) -> String {
    VersionTables::parse(SCHEME, text)
        .expect_err("the tables are refused")
        .to_string()
}

#[test]
fn two_ranges_of_one_key_may_not_overlap() {
    let text = SCALE.replace("until = \"2.0\"", "until = \"2.5\"");
    assert_eq!(
        refused(&text),
        "line 9: the ranges of `qt-config.ini › Renderer › scale` overlap: the one at line 2 and this one"
    );
}

#[test]
fn ranges_that_only_touch_do_not_overlap() {
    // SCALE's first range ends where its second begins.
    scale();
}

#[test]
fn ranges_of_different_keys_may_cover_the_same_versions() {
    let text = format!("{SCALE}\n{}", SCALE.replace("\"scale\"", "\"zoom\""));
    VersionTables::parse(SCHEME, &text).expect("two keys, each with its own ranges");
}

#[test]
fn a_range_must_hold_some_version() {
    let text = "[[enum]]\nfile = \"f\"\nkey = \"k\"\nfrom = \"2.0\"\nuntil = \"2.0\"\nvalues = { a = 0 }\n";
    assert_eq!(
        refused(text),
        "line 1: the range holds no version: `from` must be before `until`"
    );
}

#[test]
fn a_bad_version_or_field_is_refused_with_its_line() {
    let bad_version = SCALE.replace("from = \"2.0\"", "from = \"two\"");
    assert!(
        refused(&bad_version).starts_with("line 13: `two` is not a version"),
        "{}",
        refused(&bad_version)
    );
    assert_eq!(
        refused("[[enum]]\nfile = \"f\"\nkey = \"k\"\nvalues = { a = 0 }\nbogus = 1\n"),
        "line 5: unknown field `bogus` in an enum table"
    );
    assert_eq!(
        refused("[[enum]]\nfile = \"f\"\nvalues = { a = 0 }\n"),
        "line 1: an enum table needs `key`"
    );
    assert_eq!(
        refused("[[nope]]\n"),
        "line 1: unknown table `nope`: expected enum, scale, word, rename, dropped, id_form, mirror, sdl, compressed or ability"
    );
    assert!(refused("[[enum\n").starts_with("line 1: not TOML"));
}

const RENAMES: &str = r#"
[[rename]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
written_as = "scaling"
until = "2.0"

[[rename]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
written_as = "scale"
from = "2.0"
"#;

#[test]
fn a_key_is_written_under_the_name_its_range_gives() {
    let tables = VersionTables::parse(SCHEME, RENAMES).expect("valid tables");
    let written = |version: &str| match tables.rename(&key(), &v(version)) {
        Lookup::Found(rename) => rename.written_as.clone(),
        other => panic!("{version}: {other:?}"),
    };
    assert_eq!(written("1.9"), "scaling");
    assert_eq!(written("2.0"), "scale");
    assert_eq!(written("40"), "scale", "the last range is open");
}

#[test]
fn renames_of_one_key_may_not_overlap() {
    let text = RENAMES.replace("until = \"2.0\"", "until = \"2.1\"");
    assert!(refused(&text).contains("overlap"), "{}", refused(&text));
}

const ID_FORMS: &str = r#"
[[id_form]]
id = "controller"
form = "guid-with-crc"
until = "5.0"

[[id_form]]
id = "controller"
form = "guid-crc-zeroed"
from = "5.0"
"#;

#[test]
fn an_id_has_the_form_its_range_gives() {
    let tables = VersionTables::parse(SCHEME, ID_FORMS).expect("valid tables");
    let form = |version: &str| match tables.id_form("controller", &v(version)) {
        Lookup::Found(form) => form.form.clone(),
        other => panic!("{version}: {other:?}"),
    };
    assert_eq!(form("4.9"), "guid-with-crc");
    assert_eq!(form("5.0"), "guid-crc-zeroed");
    assert_eq!(tables.id_form("game", &v("5.0")), Lookup::NotTabled);
}

#[test]
fn id_forms_of_one_id_may_not_overlap() {
    let text = ID_FORMS.replace("until = \"5.0\"", "until = \"6.0\"");
    assert!(
        refused(&text).contains("the ranges of `controller` overlap"),
        "{}",
        refused(&text)
    );
}

#[test]
fn the_kinds_of_table_do_not_share_subjects() {
    let text = format!("{SCALE}{RENAMES}");
    VersionTables::parse(SCHEME, &text).expect("an enum and a rename of one key may coexist");
}

#[test]
fn a_key_is_tabled_when_any_enum_or_rename_is_about_it() {
    let tables = scale();
    assert!(tables.is_tabled(&key()));
    assert!(!tables.is_tabled(&NativeKey::new("other.ini", None, "scale")));
}

const NAMED: &str = r#"
[[enum]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
until = "2.0"
values = { low = "Low", high = "High" }
"#;

#[test]
fn a_value_translates_by_name_and_a_native_value_is_written_as_it_is() {
    let tables = scale();
    let text = |s: &str| Value::String(s.to_owned());
    assert_eq!(
        tables.translate(&key(), Some(&text("mid")), &v("2.1")),
        Ok(Translation::Named(&Value::Integer(1)))
    );
    assert_eq!(
        tables.translate(&key(), Some(&Value::Integer(7)), &v("9.0")),
        Ok(Translation::AsWritten)
    );
    assert_eq!(
        tables.translate(&key(), Some(&text("mid")), &v("1.0")),
        Err(TranslationGap::NotAValue)
    );
    assert_eq!(
        tables.translate(&key(), Some(&text("mid")), &v("9.0")),
        Err(TranslationGap::NameUnknown)
    );
}

#[test]
fn a_string_the_enum_stores_as_it_is_is_not_a_name() {
    let tables = VersionTables::parse(SCHEME, NAMED).expect("valid tables");
    let high = Value::String("High".to_owned());
    assert_eq!(
        tables.translate(&key(), Some(&high), &v("1.0")),
        Ok(Translation::AsWritten)
    );
}

#[test]
fn a_renamed_key_in_a_version_no_rename_holds_is_a_gap_whatever_its_value() {
    let text = RENAMES.replace("from = \"2.0\"", "from = \"3.0\"");
    let tables = VersionTables::parse(SCHEME, &text).expect("valid tables");
    assert_eq!(
        tables.translate(&key(), Some(&Value::Integer(1)), &v("2.5")),
        Err(TranslationGap::KeyUnknown)
    );
    assert_eq!(
        tables.translate(&key(), None, &v("2.5")),
        Err(TranslationGap::KeyUnknown),
        "unsetting the key still needs its name"
    );
}

const DROPPED: &str = r#"
[[dropped]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
from = "2.0"
"#;

fn dropping() -> VersionTables {
    VersionTables::parse(SCHEME, DROPPED).expect("valid tables")
}

#[test]
fn a_dropped_key_is_dropped_from_its_release_and_not_before() {
    let tables = dropping();
    assert_eq!(tables.dropped(&key(), &v("1.9.9")), None);
    let dropped = tables
        .dropped(&key(), &v("2.0"))
        .expect("dropped at the release that dropped it");
    assert_eq!(dropped.from, v("2.0"));
    assert!(tables.dropped(&key(), &v("7")).is_some());
}

#[test]
fn writing_a_dropped_key_is_a_gap_from_its_release_and_unsetting_it_is_not() {
    let tables = dropping();
    let value = Value::Integer(1);
    assert!(tables.is_tabled(&key()));
    assert!(tables.translate(&key(), Some(&value), &v("1.9")).is_ok());
    assert_eq!(
        tables.translate(&key(), Some(&value), &v("2.0")),
        Err(TranslationGap::KeyDropped)
    );
    assert!(
        tables.translate(&key(), None, &v("2.0")).is_ok(),
        "removing a key the target no longer reads is harmless"
    );
}

#[test]
fn a_key_dropped_twice_is_refused() {
    let twice = format!("{DROPPED}{DROPPED}");
    let err = VersionTables::parse(SCHEME, &twice).expect_err("refused");
    assert!(err.message.contains("dropped twice"), "{err}");
}

const MIRRORS: &str = r#"
[[mirror]]
file = "settings.json"
section = "automap"
key = "dolphin"
twin_file = "settings.sh"
twin_key = "autoMapDolphin"
"#;

#[test]
fn a_mirrored_key_names_its_twin_in_the_other_file() {
    let tables = VersionTables::parse(SCHEME, MIRRORS).expect("valid tables");

    let json = NativeKey::new("settings.json", Some("automap"), "dolphin");
    let twin = tables.twin(&json);

    assert_eq!(
        twin,
        Some(&NativeKey::new("settings.sh", None, "autoMapDolphin"))
    );
    assert_eq!(
        tables.twin(&NativeKey::new("settings.json", Some("automap"), "cemu")),
        None
    );
    assert_eq!(
        tables.twin(&NativeKey::new("settings.sh", None, "autoMapDolphin")),
        None,
        "a twin is not itself mirrored"
    );
}

#[test]
fn a_mirror_that_names_a_key_or_a_twin_twice_is_refused() {
    let twice_key = format!(
        "{MIRRORS}\n[[mirror]]\nfile = \"settings.json\"\nsection = \"automap\"\nkey = \"dolphin\"\ntwin_file = \"settings.sh\"\ntwin_key = \"other\"\n"
    );
    let twice_twin = format!(
        "{MIRRORS}\n[[mirror]]\nfile = \"settings.json\"\nsection = \"automap\"\nkey = \"cemu\"\ntwin_file = \"settings.sh\"\ntwin_key = \"autoMapDolphin\"\n"
    );

    let key_err = VersionTables::parse(SCHEME, &twice_key).expect_err("refused");
    let twin_err = VersionTables::parse(SCHEME, &twice_twin).expect_err("refused");

    assert!(key_err.message.contains("mirrored twice"), "{key_err}");
    assert!(twin_err.message.contains("twin of two keys"), "{twin_err}");
}

#[test]
fn a_mirror_needs_its_twin() {
    let text = "[[mirror]]\nfile = \"settings.json\"\nkey = \"a\"\ntwin_file = \"settings.sh\"\n";

    let err = VersionTables::parse(SCHEME, text).expect_err("refused");

    assert!(err.message.contains("needs `twin_key`"), "{err}");
}

const WORDS: &str = r#"
[[word]]
file = "Config.json"
key = "aspect_ratio"
until = "2.0"
words = ["Fixed4x3", "Fixed16x9"]

[[word]]
file = "Config.json"
key = "aspect_ratio"
from = "2.0"
until = "3.0"
words = ["Fixed4x3", "Fixed16x9", "Stretched"]
"#;

fn word_key() -> NativeKey {
    NativeKey::new("Config.json", None, "aspect_ratio")
}

fn words() -> VersionTables {
    VersionTables::parse(SCHEME, WORDS).expect("valid tables")
}

#[test]
fn the_words_of_the_range_that_holds_the_version_are_found_on_both_sides_of_a_boundary() {
    let tables = words();
    let at = |version: &str| match tables.words(&word_key(), &v(version)) {
        Lookup::Found(table) => table.words.clone(),
        other => panic!("{version}: {other:?}"),
    };
    assert_eq!(at("1.9.9"), ["Fixed4x3", "Fixed16x9"]);
    assert_eq!(at("2.0"), ["Fixed4x3", "Fixed16x9", "Stretched"]);
}

#[test]
fn a_version_past_every_range_of_words_is_unknown_and_a_key_with_none_is_not_tabled() {
    let tables = words();
    assert_eq!(tables.words(&word_key(), &v("3.0")), Lookup::Unknown);
    assert_eq!(
        tables.words(&NativeKey::new("Config.json", None, "other"), &v("1.0")),
        Lookup::NotTabled
    );
}

#[test]
fn words_do_not_make_a_key_need_a_translation() {
    let tables = words();
    assert!(!tables.is_tabled(&word_key()));
    assert!(!tables.needs_version(&word_key(), Some(&Value::String("Fixed4x3".into()))));
}

#[test]
fn ranges_of_words_of_one_key_may_not_overlap_and_need_their_words() {
    let overlapping = format!(
        "{WORDS}{}",
        WORDS.replace("until = \"2.0\"", "until = \"2.5\"")
    );
    assert!(
        VersionTables::parse(SCHEME, &overlapping)
            .expect_err("overlap")
            .message
            .contains("overlap")
    );
    let bare = "[[word]]\nfile = \"a\"\nkey = \"b\"\n";
    assert!(
        VersionTables::parse(SCHEME, bare)
            .expect_err("no words")
            .message
            .contains("words")
    );
}

const CAPS: &str = r#"
[[scale]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
until = "2.0"
max = 10

[[scale]]
file = "qt-config.ini"
section = "Renderer"
key = "scale"
from = "2.0"
until = "3.0"
max = 18
"#;

fn cap_at(tables: &VersionTables, version: &str) -> Lookup<u32> {
    match tables.scale(&key(), &v(version)) {
        Lookup::Found(table) => Lookup::Found(table.max),
        Lookup::Unknown => Lookup::Unknown,
        Lookup::NotTabled => Lookup::NotTabled,
    }
}

#[test]
fn the_largest_multiplier_is_the_one_of_the_range_holding_the_version_on_both_sides_of_a_boundary()
{
    let tables = VersionTables::parse(SCHEME, CAPS).expect("valid tables");

    assert_eq!(cap_at(&tables, "1.9.9"), Lookup::Found(10));
    assert_eq!(cap_at(&tables, "2.0"), Lookup::Found(18));
    assert_eq!(cap_at(&tables, "3.0"), Lookup::Unknown);
    assert_eq!(
        cap_at(&VersionTables::parse(SCHEME, SCALE).expect("valid"), "1.0"),
        Lookup::NotTabled
    );
}

#[test]
fn a_scale_without_a_largest_multiplier_is_refused() {
    let err = VersionTables::parse(SCHEME, "[[scale]]\nfile = \"a\"\nkey = \"b\"\n")
        .expect_err("max is needed");

    assert!(err.message.contains("max"), "{err}");
}

#[test]
fn a_stored_value_is_named_by_the_table_of_the_version_asked_about() {
    let tables = scale();

    // The same stored 1 is `high` below the boundary and `mid` at it.
    assert_eq!(
        tables.name_of(&key(), &Value::Integer(1), &v("1.9.9")),
        Named::Is("high")
    );
    assert_eq!(
        tables.name_of(&key(), &Value::Integer(1), &v("2.0")),
        Named::Is("mid")
    );
}

#[test]
fn a_stored_value_no_name_goes_by_and_a_version_no_table_holds_say_so() {
    let tables = scale();

    assert_eq!(
        tables.name_of(&key(), &Value::Integer(2), &v("1.0")),
        Named::NoName,
        "the older table has no 2"
    );
    assert_eq!(
        tables.name_of(&key(), &Value::Integer(1), &v("3.0")),
        Named::Unknown,
        "no table holds 3.0"
    );
    let other = NativeKey::new("qt-config.ini", Some("Renderer"), "other");
    assert_eq!(
        tables.name_of(&other, &Value::Integer(1), &v("2.0")),
        Named::NotTabled
    );
}
