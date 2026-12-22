//! The `[[sdl]]` rows: which SDL an emulator reads input through, and the hints it sets.

use super::*;

const SCHEME: VersionScheme = VersionScheme::Dotted;

fn v(text: &str) -> Version {
    SCHEME.parse(text).expect("a version")
}

const TABLE: &str = r#"
[[sdl]]
until = "2.0"
major = 2

[[sdl]]
from = "2.0"
major = 3
hints = ["SDL_JOYSTICK_HIDAPI_JOY_CONS=1", "SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS=0"]
"#;

fn tables() -> VersionTables {
    VersionTables::parse(SCHEME, TABLE).expect("valid tables")
}

fn major(tables: &VersionTables, version: Option<&str>) -> Option<u8> {
    let version = version.map(v);
    tables.sdl(version.as_ref()).map(|row| row.major)
}

#[test]
fn the_row_whose_range_holds_the_version_gives_the_sdl_major_on_both_sides_of_a_boundary() {
    let tables = tables();

    assert_eq!(major(&tables, Some("1.9.9")), Some(2));
    assert_eq!(major(&tables, Some("2.0")), Some(3));
}

#[test]
fn a_row_gives_its_hints_as_names_and_values() {
    let tables = tables();
    let version = v("2.1");

    let row = tables.sdl(Some(&version)).expect("a row");

    assert_eq!(
        row.hints,
        [
            ("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned()),
            (
                "SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS".to_owned(),
                "0".to_owned()
            ),
        ]
    );
}

#[test]
fn a_row_with_no_hints_has_none() {
    let tables = tables();
    let version = v("1.0");

    assert!(tables.sdl(Some(&version)).expect("a row").hints.is_empty());
}

#[test]
fn a_version_that_is_not_known_gets_the_newest_row() {
    assert_eq!(major(&tables(), None), Some(3));
}

#[test]
fn a_version_newer_than_every_range_gets_the_newest_row() {
    let closed = r#"
[[sdl]]
until = "2.0"
major = 2

[[sdl]]
from = "2.0"
until = "3.0"
major = 3
"#;
    let tables = VersionTables::parse(SCHEME, closed).expect("valid tables");

    assert_eq!(major(&tables, Some("9.0")), Some(3));
}

#[test]
fn tables_without_an_sdl_row_have_none() {
    let tables = VersionTables::parse(SCHEME, "").expect("valid tables");

    assert_eq!(major(&tables, Some("1.0")), None);
}

#[test]
fn two_rows_that_hold_the_same_version_are_refused() {
    let overlapping = "[[sdl]]\nmajor = 2\n\n[[sdl]]\nfrom = \"2.0\"\nmajor = 3\n";

    let err = VersionTables::parse(SCHEME, overlapping).expect_err("overlap");

    assert!(err.message.contains("overlap"), "{err}");
}

#[test]
fn a_row_needs_its_major() {
    let err = VersionTables::parse(SCHEME, "[[sdl]]\nhints = []\n").expect_err("no major");

    assert!(err.message.contains("needs `major`"), "{err}");
}

#[test]
fn an_sdl_major_other_than_2_or_3_is_refused() {
    let err = VersionTables::parse(SCHEME, "[[sdl]]\nmajor = 4\n").expect_err("no SDL4");

    assert!(err.message.contains("2 or 3"), "{err}");
}

#[test]
fn a_hint_is_a_name_and_a_value() {
    let err = VersionTables::parse(SCHEME, "[[sdl]]\nmajor = 3\nhints = [\"NO_EQUALS\"]\n")
        .expect_err("bad hint");

    assert!(err.message.contains("NAME=VALUE"), "{err}");
}
