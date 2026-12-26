use super::*;

/// shadPS4's patch repository file for Bloodborne, as an excerpt (see the fixture's `SOURCE`).
fn shipped() -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "tests/fixtures/homes/shadps4-patches/home/.local/share/shadPS4/patches/shadPS4/Bloodborne.xml",
    ))
    .expect("the fixture")
}

const SKIP: &str = "Skip Intro + warning message";
const SSR: &str = "Enable Screen Space Reflections (READ NOTE)";
const TEXT: &str = "50% Text scale";

#[test]
fn the_title_ids_and_the_patch_names_are_read_and_none_is_on() {
    let doc = open("Bloodborne.xml", &shipped()).unwrap();

    assert_eq!(title_ids(&doc).unwrap().len(), 8);
    assert_eq!(title_ids(&doc).unwrap()[6], "CUSA03023");
    assert_eq!(
        names(&doc).unwrap(),
        [
            SKIP,
            SSR,
            TEXT,
            "Model LOD 2 (Lowest model detail)",
            "Increased Graphics Heap Sizes"
        ]
    );
    assert_eq!(enabled(&doc).unwrap(), Vec::<String>::new());
}

#[test]
fn a_patch_is_turned_on_and_the_others_off_by_one_attribute_each() {
    let text = shipped();
    let mut doc = open("Bloodborne.xml", &text).unwrap();

    decide(&mut doc, "Bloodborne.xml", &|name| {
        name == SSR || name == TEXT
    })
    .unwrap();

    assert_eq!(enabled(&doc).unwrap(), [SSR, TEXT]);
    let written = doc.render();
    assert_eq!(written.matches("isEnabled=\"true\"").count(), 2);
    assert_eq!(written.matches("isEnabled=\"false\"").count(), 3);
    // Only the attributes were added: taking them out gives the file back, byte for byte.
    let without = written
        .replace(" isEnabled=\"true\"", "")
        .replace(" isEnabled=\"false\"", "");
    assert_eq!(without, text);
}

#[test]
fn a_patch_that_is_on_and_wanted_changes_no_byte_and_deciding_two_keeps_both_on() {
    let mut doc = open("Bloodborne.xml", &shipped()).unwrap();
    decide(&mut doc, "Bloodborne.xml", &|name| name == SSR).unwrap();
    let first = doc.render().to_owned();

    decide(&mut doc, "Bloodborne.xml", &|name| name == SSR).unwrap();
    assert_eq!(doc.render(), first);

    decide(&mut doc, "Bloodborne.xml", &|name| {
        name == SSR || name == TEXT
    })
    .unwrap();
    assert_eq!(enabled(&doc).unwrap(), [SSR, TEXT]);
    assert_eq!(doc.render().matches("isEnabled=").count(), 5);
}

#[test]
fn a_file_that_is_not_xml_is_refused_with_its_line() {
    let err = open("Bad.xml", "<Patch>\n  <Metadata\n")
        .err()
        .expect("refused");

    assert_eq!(err.file, "Bad.xml");
    assert!(err.line.is_some());
}
