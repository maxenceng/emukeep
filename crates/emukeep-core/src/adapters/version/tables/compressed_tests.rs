//! The `[[compressed]]` rows: the versions of an emulator that read its compressed game files
//! without them being decompressed first.

use super::*;

const SCHEME: VersionScheme = VersionScheme::Dotted;

fn v(text: &str) -> Version {
    SCHEME.parse(text).expect("a version")
}

fn tables() -> VersionTables {
    VersionTables::parse(SCHEME, "[[compressed]]\nfrom = \"2.0\"\n").expect("valid tables")
}

#[test]
fn a_version_reads_compressed_files_from_the_row_that_starts_at_it_and_not_before() {
    let tables = tables();

    assert!(!tables.reads_compressed(Some(&v("1.9.9"))));
    assert!(tables.reads_compressed(Some(&v("2.0"))));
    assert!(tables.reads_compressed(Some(&v("3.1"))));
}

#[test]
fn a_version_that_cannot_be_read_does_not_read_them() {
    assert!(!tables().reads_compressed(None));
}

#[test]
fn tables_without_the_row_read_none() {
    let tables = VersionTables::parse(SCHEME, "").expect("valid tables");

    assert!(!tables.reads_compressed(Some(&v("9.0"))));
}

#[test]
fn two_rows_that_hold_the_same_version_are_refused() {
    let err = VersionTables::parse(SCHEME, "[[compressed]]\n\n[[compressed]]\nfrom = \"2.0\"\n")
        .expect_err("overlap");

    assert!(err.message.contains("overlap"), "{err}");
}

#[test]
fn a_row_takes_no_field_but_its_range() {
    let err = VersionTables::parse(SCHEME, "[[compressed]]\nmajor = 2\n").expect_err("a field");

    assert!(err.message.contains("unknown field"), "{err}");
}

#[test]
fn the_first_version_that_reads_them_is_the_earliest_start_of_a_row_and_none_without_one() {
    let two_rows = VersionTables::parse(
        SCHEME,
        "[[compressed]]\nfrom = \"3.0\"\n\n[[compressed]]\nfrom = \"2.0\"\nuntil = \"2.5\"\n",
    )
    .expect("valid tables");
    let none = VersionTables::parse(SCHEME, "").expect("valid tables");

    assert_eq!(two_rows.reads_compressed_from(), Some(&v("2.0")));
    assert_eq!(tables().reads_compressed_from(), Some(&v("2.0")));
    assert_eq!(none.reads_compressed_from(), None);
}
