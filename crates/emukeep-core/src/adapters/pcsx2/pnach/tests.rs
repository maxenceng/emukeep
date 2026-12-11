use super::*;

#[test]
fn a_patch_is_named_by_the_line_in_brackets_above_it() {
    let text = "gametitle=Example\n\n[Widescreen 16:9]\ngsaspectratio=16:9\npatch=1,EE,00000000,word,00000000\n[60 fps]\npatch=1,EE,00000004,word,00000000\n";
    assert_eq!(names(text), ["Widescreen 16:9", "60 fps"]);
}

#[test]
fn a_name_is_taken_as_written_between_the_outer_brackets() {
    assert_eq!(
        names("[ spaced ]\n[a [b] c]\n[x]\n"),
        [" spaced ", "a [b] c", "x"]
    );
}

#[test]
fn an_empty_name_and_a_line_that_is_not_closed_are_not_names() {
    assert_eq!(names("[]\n[open\nclosed]\n[ok]\n"), ["ok"]);
}

#[test]
fn a_name_is_listed_once_and_line_endings_and_surrounding_space_are_ignored() {
    assert_eq!(names("  [a]  \r\n\t[b]\r\n[a]\r\n"), ["a", "b"]);
}

#[test]
fn a_comment_starts_at_two_slashes_anywhere_in_the_line() {
    // A line that is a comment is not a name.
    assert_eq!(names("// [hidden]\n[shown]\n"), ["shown"]);
    // The text before a trailing comment is not trimmed again: PCSX2 sees `[x] ` and reads no
    // name from it, where `[x]// note` is the name x.
    assert_eq!(names("[x] // note\n[y]// note\n"), ["y"]);
    // Two slashes inside a name end the line there, so the name is not closed.
    assert_eq!(names("[a//b]\n"), Vec::<String>::new());
}

#[test]
fn a_patch_line_before_the_first_name_is_an_unlabelled_patch() {
    assert!(has_unlabelled_patch(
        "patch=1,EE,00000000,word,00000000\n[a]\n"
    ));
    assert!(has_unlabelled_patch(
        "gametitle=x\n  patch = 1,EE,00000000,word,00000000\n"
    ));
    assert!(has_unlabelled_patch("// note\n\npatch=1,EE,0,word,0\n"));
}

#[test]
fn a_name_before_the_first_patch_line_means_there_is_none() {
    assert!(!has_unlabelled_patch(
        "[a]\npatch=1,EE,00000000,word,00000000\n"
    ));
    assert!(!has_unlabelled_patch(
        "gametitle=x\n[a]\npatch=1,EE,0,word,0\n"
    ));
    assert!(!has_unlabelled_patch(""));
    assert!(
        !has_unlabelled_patch("gsaspectratio=16:9\n"),
        "only patch lines count"
    );
    assert!(
        !has_unlabelled_patch("dpatch=1\n"),
        "a dynamic patch does not count"
    );
    assert!(
        !has_unlabelled_patch("// patch=1,EE,0,word,0\n"),
        "a comment is not a patch"
    );
    assert!(
        !has_unlabelled_patch("patchx=1\n"),
        "the key is patch exactly"
    );
}

#[test]
fn a_game_has_the_files_named_with_its_serial_and_crc_or_its_crc_alone() {
    let is = |name| is_for_game(name, "SLUS-21269", "28703748");
    assert!(is("SLUS-21269_28703748.pnach"));
    assert!(
        is("SLUS-21269_28703748 extra fps.pnach"),
        "anything may follow the crc"
    );
    assert!(is("SLUS-21269_28703748-widescreen.pnach"));
    assert!(is("28703748.pnach"), "a file with no serial");
    assert!(is("28703748_widescreen.pnach"));
    assert!(is("slus-21269_28703748.PNACH"), "the match ignores case");

    assert!(!is("SLUS-21269_28703749.pnach"), "another crc");
    assert!(!is("SLUS-21270_28703748.pnach"), "another serial");
    assert!(!is("SLUS-21269.pnach"), "a serial alone is not a crc");
    assert!(!is("SLUS-21269_28703748.txt"));
    assert!(!is("SLUS-21269_28703748.pnach.bak"));
    assert!(!is("old_28703748.pnach"), "the crc must start the name");
    assert!(!is("pnach"));
}

#[test]
fn a_pnach_file_renders_its_text_and_has_no_keys() {
    let mut file = PnachFile::new("SLUS-21269_28703748.pnach", "[a]\n");
    let key = NativeKey::new("x", Some("s"), "k");
    assert_eq!(file.render(), "[a]\n");
    assert_eq!(file.get(&key), Ok(None));
    assert!(file.set(&key, &Value::Integer(1)).is_err());
    assert!(file.unset(&key).is_err());
}
