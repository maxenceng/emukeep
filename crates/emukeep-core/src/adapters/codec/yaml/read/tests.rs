use super::*;

fn read(text: &str) -> YamlValue {
    read_yaml("patch.yml", text, &[]).unwrap()
}

fn scalar(text: &str) -> YamlValue {
    YamlValue::Scalar(text.to_owned())
}

#[test]
fn a_flow_list_is_a_list_of_its_items_and_a_comment_after_it_is_dropped() {
    let found = read(
        "Patch:\n  - [ be32, 0x0001b964, 0x496ac2cd ] # jump to code cave\n  - [ be16, 0x1, \"two words\" ]\n",
    );

    let patch = found.get("Patch").unwrap().items();
    assert_eq!(
        patch[0],
        YamlValue::List(vec![
            scalar("be32"),
            scalar("0x0001b964"),
            scalar("0x496ac2cd")
        ])
    );
    assert_eq!(patch[1].items()[2], scalar("two words"));
}

#[test]
fn an_alias_stands_for_the_anchored_value_wherever_it_is_used() {
    let found = read(
        "Anchors:\n  title: &title\n    \"Jak\":\n      NPUA80706: [ 01.00 ]\n  note: &note\n    \"A long note\"\n\nPPU-1:\n  \"Fix\":\n    Games: *title\n    Notes: *note\n    Extra: [ *note, \"tail\" ]\n",
    );

    let patch = found.get("PPU-1").unwrap().get("Fix").unwrap();
    let games = patch.get("Games").unwrap();
    assert_eq!(
        games.get("Jak").unwrap().get("NPUA80706").unwrap().items(),
        [scalar("01.00")]
    );
    assert_eq!(patch.get("Notes").unwrap(), &scalar("A long note"));
    assert_eq!(
        patch.get("Extra").unwrap().items()[0],
        scalar("A long note")
    );
}

#[test]
fn an_anchor_before_a_plain_value_is_read_and_a_key_may_repeat() {
    let found = read("Anchors:\n  v: &v 3.5\nAnchors:\n  w: *v\n");

    assert_eq!(found.entries().len(), 2);
    assert_eq!(found.entries()[1].1.get("w"), Some(&scalar("3.5")));
}

#[test]
fn values_under_a_skipped_key_are_read_for_their_syntax_but_not_kept() {
    let found = read_yaml(
        "patch.yml",
        "a:\n  Patch:\n    - [ be32, 1, 2 ]\n  Other: 1\n",
        &["Patch"],
    )
    .unwrap();

    assert_eq!(found.get("a").unwrap().get("Patch"), Some(&YamlValue::Null));
    assert_eq!(found.get("a").unwrap().get("Other"), Some(&scalar("1")));
    let broken = read_yaml("patch.yml", "a:\n  Patch:\n    - [ be32, 1\n", &["Patch"]);
    assert!(broken.is_err());
}

#[test]
fn what_it_cannot_read_is_refused_naming_the_file_and_the_line() {
    for (text, line) in [
        ("a: 1\nb: { x: 1 }\n", 2),
        ("a: 1\nb: [ 1, 2\n", 2),
        ("a: *nobody\n", 1),
        ("a: !!str 1\n", 1),
        ("a: 1\n---\nb: 2\n", 2),
        ("a: 1\n\tb: 2\n", 2),
        ("a: [ 1, [ 2 ] ] x\n", 1),
    ] {
        let err = read_yaml("patch.yml", text, &[]).unwrap_err();
        assert_eq!(err.file, "patch.yml", "{text:?}");
        assert_eq!(err.line, Some(line), "{text:?}: {err}");
    }
}

#[test]
fn a_patch_file_rpcs3_ships_is_read_with_its_anchors_and_flow_lists() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/homes/rpcs3-patches/home/.config/rpcs3/patches/patch.yml");
    let text = std::fs::read_to_string(path).unwrap();

    let found = read_yaml("patch.yml", &text, &["Patch", "Notes"]).unwrap();

    assert_eq!(found.get("Version"), Some(&scalar("1.2")));
    let jak = found
        .get("PPU-caef4935039b5cd5fb68999ae67aeff688f3a863")
        .unwrap()
        .get("1280x720 Resolution")
        .unwrap();
    let games = jak.get("Games").unwrap();
    let title = games.get("Jak and Daxter: The Precursor Legacy").unwrap();
    assert_eq!(title.get("NPUA80706").unwrap().items(), [scalar("01.00")]);
    let borderlands = found
        .get("PPU-70ce632c4b8910f8f2d3eb5ed97ae29fae31d5f0")
        .unwrap()
        .get("God Mode")
        .unwrap()
        .get("Games")
        .unwrap();
    assert_eq!(
        borderlands
            .get("Borderlands 2")
            .unwrap()
            .get("BLUS30982")
            .unwrap()
            .items(),
        [scalar("01.15")]
    );
}
