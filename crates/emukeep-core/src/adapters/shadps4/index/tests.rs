use super::*;
use crate::adapters::codec::{Format, open};

#[test]
fn an_index_maps_files_to_serials_and_a_serial_is_found_in_the_files_that_list_it() {
    let index = Index::read(
        "files.json",
        "{\"B.xml\": [\"CUSA00001\", \"CUSA00207\"], \"A.xml\": [\"CUSA00207\"], \"C.xml\": []}",
    )
    .unwrap();

    assert_eq!(index.files_for("CUSA00207"), ["A.xml", "B.xml"]);
    assert_eq!(index.files_for("CUSA00001"), ["B.xml"]);
    assert!(index.files_for("CUSA99999").is_empty());
}

#[test]
fn something_that_is_no_index_is_refused_naming_the_file() {
    for text in ["[\"A.xml\"]", "{\"A.xml\": {\"x\": \"CUSA00001\"}}"] {
        let err = Index::read("files.json", text).unwrap_err();
        assert_eq!(err.file, "files.json", "{text}");
        assert!(err.message.contains("not a patch index"), "{err}");
    }
    let err = Index::read("files.json", "{\n \"A.xml\": }").unwrap_err();
    assert_eq!(err.line, Some(2));
}

#[test]
fn an_entry_is_added_beside_the_others_and_replaced_in_place() {
    let mut codec = open(Format::Json, "files.json", "{\"A.xml\": [\"CUSA00001\"]}").unwrap();

    record(
        codec.as_mut(),
        "files.json",
        "B.xml",
        &["CUSA00207".to_owned()],
    )
    .unwrap();
    record(
        codec.as_mut(),
        "files.json",
        "A.xml",
        &["CUSA00002".to_owned()],
    )
    .unwrap();

    assert_eq!(
        codec.render(),
        "{\"A.xml\": [\"CUSA00002\"], \"B.xml\": [\"CUSA00207\"]}"
    );
}
