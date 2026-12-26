use super::*;
use crate::adapters::codec::{Format, open};

fn serial() -> Serial {
    Serial::parse(crate::adapters::SerialForm::Ps3, "NPUA80706").unwrap()
}

fn chain(hash: &str, name: &str, version: &str) -> Chain {
    Chain {
        hash: hash.to_owned(),
        name: name.to_owned(),
        title: "Jak and Daxter: The Precursor Legacy".to_owned(),
        version: version.to_owned(),
    }
}

fn decided(text: &str, wanted: &[Chain]) -> String {
    let mut config = open(Format::Yaml, FILE, text).unwrap();
    start(config.as_mut(), &serial(), wanted).unwrap();
    config.render().to_owned()
}

#[test]
fn a_patch_is_enabled_down_to_its_version_in_a_file_that_has_none() {
    let written = decided("", &[chain("PPU-caef49", "1280x720 Resolution", "01.00")]);

    assert_eq!(
        written,
        "PPU-caef49:\n  1280x720 Resolution:\n    \"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:\n          Enabled: true\n"
    );
}

#[test]
fn every_version_and_hash_given_is_written() {
    let written = decided(
        "",
        &[
            chain("PPU-a", "Fix", "01.00"),
            chain("PPU-a", "Fix", "01.01"),
            chain("PPU-b", "Fix", "01.00"),
        ],
    );

    assert_eq!(written.matches("Enabled: true").count(), 3);
    assert!(written.contains("01.01:"));
    assert!(written.contains("PPU-b:"));
}

#[test]
fn other_patches_of_the_game_that_are_on_go_off_and_keep_what_they_hold() {
    let text = "PPU-a:\n  Old:\n    \"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:\n          Enabled: true\n          Configurable Values:\n            Scale:\n              Value: 2\n";

    let written = decided(text, &[chain("PPU-b", "New", "01.00")]);

    assert!(
        written.starts_with(&text.replace("Enabled: true", "Enabled: false")),
        "{written}"
    );
    assert!(written.contains("Configurable Values:\n            Scale:\n              Value: 2\n"));
    assert!(written.contains("PPU-b:\n  New:"));
}

#[test]
fn another_game_and_a_patch_that_is_off_are_left_as_they_are() {
    let text = "PPU-a:\n  Other game:\n    \"Fallout\":\n      BLES00335:\n        01.61:\n          Enabled: true\n  Off:\n    \"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:\n          Enabled: false\n";

    assert_eq!(decided(text, &[]), text);
    let written = decided(text, &[chain("PPU-b", "New", "01.00")]);
    assert!(written.starts_with(text));
}

#[test]
fn a_patch_that_is_on_already_changes_no_byte() {
    let text = "PPU-a:\n  Fix:\n    \"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:\n          Enabled: true # kept\n";

    assert_eq!(decided(text, &[chain("PPU-a", "Fix", "01.00")]), text);
}

#[test]
fn a_bare_boolean_is_read_as_the_entry_and_written_the_same_way() {
    let game = "\"Jak and Daxter: The Precursor Legacy\":\n      NPUA80706:\n        01.00:";
    let text = format!("PPU-a:\n  Fix:\n    {game} false\n  Gone:\n    {game} true\n");

    let written = decided(&text, &[chain("PPU-a", "Fix", "01.00")]);

    assert_eq!(
        written,
        format!("PPU-a:\n  Fix:\n    {game} true\n  Gone:\n    {game} false\n")
    );
}

#[test]
fn a_name_with_a_slash_is_one_name() {
    let written = decided("", &[chain("PPU-a", "16/9 Fix", "01.00")]);

    assert!(written.contains("\n  16/9 Fix:\n"), "{written}");
}

#[test]
fn a_file_the_codec_cannot_read_is_refused_with_its_line_and_nothing_is_written() {
    let err = open(Format::Yaml, FILE, "a: 1\nb: [ 1, 2 ]\n")
        .err()
        .expect("refused");

    assert_eq!(err.file, FILE);
    assert_eq!(err.line, Some(2));
}

#[test]
fn adding_a_patch_keeps_the_others_that_are_on() {
    let first = decided("", &[chain("PPU-a", "First", "01.00")]);
    let mut config = open(Format::Yaml, FILE, &first).unwrap();

    add(
        config.as_mut(),
        &serial(),
        &[chain("PPU-b", "Second", "01.00")],
    )
    .unwrap();

    let written = config.render();
    assert!(written.starts_with(&first), "{written}");
    assert_eq!(written.matches("Enabled: true").count(), 2);
}
