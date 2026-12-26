use super::*;

/// RPCS3's downloaded patch file, as an excerpt (see the fixture's `SOURCE`).
fn shipped() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/homes/rpcs3-patches/home/.config/rpcs3/patches/patch.yml"),
    )
    .expect("the fixture")
}

fn serial(text: &str) -> Serial {
    Serial::parse(crate::adapters::SerialForm::Ps3, text).expect("a serial")
}

fn listed(serial_text: &str) -> Vec<(String, String, String, Vec<String>)> {
    listings("patch.yml", &shipped(), &serial(serial_text))
        .expect("readable")
        .into_iter()
        .map(|l| (l.hash, l.name, l.title, l.versions))
        .collect()
}

fn words(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn a_serial_is_found_with_the_hash_name_title_and_versions_that_list_it() {
    assert_eq!(
        listed("NPUA80706"),
        [(
            "PPU-caef4935039b5cd5fb68999ae67aeff688f3a863".to_owned(),
            "1280x720 Resolution".to_owned(),
            "Jak and Daxter: The Precursor Legacy".to_owned(),
            words(&["01.00"]),
        )]
    );
}

#[test]
fn a_serial_under_two_hashes_is_listed_once_for_each() {
    let found = listed("BLES00335");

    let hashes: Vec<(&str, &[String])> = found
        .iter()
        .map(|(hash, _, _, versions)| (hash.as_str(), versions.as_slice()))
        .collect();
    assert_eq!(
        hashes,
        [
            (
                "PPU-499ef508be74e55261bf810e07271147e424cfd0",
                words(&["01.61"]).as_slice()
            ),
            (
                "PPU-ba9dbb848fd6307475aa956beaef09281199f459",
                words(&["01.00"]).as_slice()
            ),
        ]
    );
    assert!(
        found
            .iter()
            .all(|(_, name, title, _)| name == "60 FPS" && title == "Fallout 3")
    );
}

#[test]
fn games_an_alias_stands_for_are_read_and_a_serial_no_patch_lists_has_none() {
    let names: Vec<String> = listed("BLUS30982").into_iter().map(|l| l.1).collect();
    assert_eq!(
        names,
        [
            "God Mode",
            "Infinite Ammo",
            "Max Cash",
            "Max Experience on Gain",
            "Unlock FPS"
        ]
    );
    assert!(listed("BLES99999").is_empty());
}

#[test]
fn several_versions_are_all_kept() {
    let text = "PPU-1:\n  \"Fix\":\n    Games:\n      \"Game\":\n        BLES00001: [ 01.00, 01.01 ]\n        BLES00002: [ 01.00 ]\n    Patch:\n      - [ be32, 0x1, 0x2 ]\n";

    let found = listings("a_patch.yml", text, &serial("BLES00001")).unwrap();

    assert_eq!(found[0].versions, words(&["01.00", "01.01"]));
}

#[test]
fn a_file_that_cannot_be_read_is_refused_naming_the_file_and_the_line() {
    let text = "PPU-1:\n  \"Fix\":\n    Games: { Game: 1 }\n";

    let err = listings("NPUA80706_patch.yml", text, &serial("BLES00001")).unwrap_err();

    assert_eq!(err.file, "NPUA80706_patch.yml");
    assert_eq!(err.line, Some(3));
}
