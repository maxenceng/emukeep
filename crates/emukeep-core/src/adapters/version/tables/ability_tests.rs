//! The `[[ability]]` rows: from which version an emulator does something that makes an import
//! step needless, such as booting a disc image as it is.

use super::*;

const SCHEME: VersionScheme = VersionScheme::Dotted;

fn v(text: &str) -> Version {
    SCHEME.parse(text).expect("a version")
}

fn tables() -> VersionTables {
    VersionTables::parse(
        SCHEME,
        "[[ability]]\nname = \"boots_iso\"\nfrom = \"2.0\"\n\n[[ability]]\nname = \"boots_encrypted_iso\"\nfrom = \"3.0\"\n",
    )
    .expect("valid tables")
}

#[test]
fn a_version_has_an_ability_from_the_row_that_starts_at_it_and_not_before() {
    let tables = tables();

    assert!(!tables.has(Ability::BootsIso, Some(&v("1.9.9"))));
    assert!(tables.has(Ability::BootsIso, Some(&v("2.0"))));
    assert!(!tables.has(Ability::BootsEncryptedIso, Some(&v("2.5"))));
    assert!(tables.has(Ability::BootsEncryptedIso, Some(&v("3.0"))));
}

#[test]
fn a_version_that_cannot_be_read_has_no_ability() {
    assert!(!tables().has(Ability::BootsIso, None));
}

#[test]
fn the_first_version_with_an_ability_is_the_earliest_start_of_its_rows() {
    let tables = tables();

    assert_eq!(tables.has_from(Ability::BootsIso), Some(&v("2.0")));
    assert_eq!(tables.has_from(Ability::BootsEncryptedIso), Some(&v("3.0")));
    let none = VersionTables::parse(SCHEME, "").expect("valid tables");
    assert_eq!(none.has_from(Ability::BootsIso), None);
}

#[test]
fn two_rows_of_one_ability_that_hold_the_same_version_are_refused_and_of_two_are_not() {
    let err = VersionTables::parse(
        SCHEME,
        "[[ability]]\nname = \"boots_iso\"\n\n[[ability]]\nname = \"boots_iso\"\nfrom = \"2.0\"\n",
    )
    .expect_err("overlap");

    assert!(err.message.contains("overlap"), "{err}");
    assert!(tables().has(Ability::BootsIso, Some(&v("3.0"))));
}

#[test]
fn an_ability_with_no_name_or_an_unknown_name_is_refused_with_the_names_there_are() {
    let unknown =
        VersionTables::parse(SCHEME, "[[ability]]\nname = \"flies\"\n").expect_err("unknown name");
    let nameless =
        VersionTables::parse(SCHEME, "[[ability]]\nfrom = \"2.0\"\n").expect_err("no name");

    assert!(
        unknown
            .message
            .contains("unknown ability `flies`: expected boots_iso or boots_encrypted_iso"),
        "{unknown}"
    );
    assert!(nameless.message.contains("name"), "{nameless}");
}
