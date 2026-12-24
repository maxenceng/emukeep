//! What the Switch importer asks the adapters before it places anything: ES-DE's `switch` folder and
//! extensions, and Eden's content folder, keys and abilities. Fixture homes only.

mod support;

use std::path::PathBuf;

use emukeep_core::import::switch::{Facts, facts};
use support::switch::SwitchHome;

fn eden(facts: &Facts) -> &emukeep_core::import::switch::EdenFacts {
    facts.eden.as_ref().expect("an Eden")
}

#[test]
fn the_rom_folder_is_the_one_es_de_names_for_its_switch_system() {
    let home = SwitchHome::new();

    let found = facts(&home.registry());

    assert_eq!(found.roms, Ok(home.path("roms/switch")));
    assert!(found.es_de_lists(".nsp"));
    assert!(found.es_de_lists(".XCI"));
    assert!(!found.es_de_lists(".nsz"), "ES-DE's own list has no .nsz");
}

#[test]
fn a_custom_switch_system_is_the_one_whose_extensions_count() {
    let home = SwitchHome::new();
    home.esde_lists_compressed();

    let found = facts(&home.registry());

    assert!(found.es_de_lists(".nsz"));
    assert!(found.es_de_lists(".xcz"));
}

#[test]
fn a_home_without_es_de_has_no_rom_folder_and_says_why() {
    let home = SwitchHome::new();
    std::fs::remove_dir_all(home.path("ES-DE")).expect("remove ES-DE");

    let found = facts(&home.registry());

    assert!(
        found
            .roms
            .as_ref()
            .is_err_and(|why| why.contains("ES-DE was not found")),
        "{:?}",
        found.roms
    );
    assert!(!found.es_de_lists(".nsp"));
}

#[test]
fn eden_gives_its_first_content_folder_its_keys_and_whether_it_reads_compressed_files() {
    let home = SwitchHome::new();
    home.content_folders(&[&home.path("first"), &home.path("second")]);

    let found = facts(&home.registry());

    assert_eq!(eden(&found).content_folder, Some(home.path("first")));
    assert_eq!(eden(&found).keys, home.path(".local/share/eden/keys"));
    assert!(!eden(&found).reads_compressed, "0.2.1");
    home.eden_version("v0.2.2-rc0");
    assert!(eden(&facts(&home.registry())).reads_compressed);
}

#[test]
fn an_eden_with_no_content_folder_has_none() {
    let home = SwitchHome::new();
    home.content_folders(&[]);

    assert_eq!(eden(&facts(&home.registry())).content_folder, None);
}

#[test]
fn no_eden_is_an_error_that_says_so() {
    let home = SwitchHome::new();
    home.without_eden();

    let found = facts(&home.registry());

    assert!(
        found
            .eden
            .as_ref()
            .is_err_and(|why| why.contains("Eden was not found")),
        "{:?}",
        found.eden
    );
    let _: PathBuf = home.path("x");
}
