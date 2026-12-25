//! Compressed Switch files: kept as they are when Eden reads them (and, for a base game, ES-DE
//! lists them), else decompressed with the user's `nsz` into the library. A fake `nsz` stands in.

mod support;

use emukeep_core::import::pass::Found;
use emukeep_testkit::switch;
use support::switch::{Behaviour, SwitchHome, fake_nsz};

const BASE: &str = "Game [0100AAAA00000000][v0]";
const UPDATE: &str = "Game [0100AAAA00000800][v65536]";

fn nsz_names(home: &SwitchHome, folder: &str) -> Vec<String> {
    home.names(folder)
}

fn reason(found: &[Found]) -> String {
    match found {
        [Found::Failed { reason, .. }] => reason.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_block_compressed_update_is_kept_compressed_when_eden_reads_it_and_not_before() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    let bytes = switch::nsz(None, true);

    home.eden_version("v0.2.2-rc0");
    let new = home.download(&format!("{UPDATE}.nsz"), &bytes);
    let kept = home.import(nsz.options(), &new);
    let calls_for_new_eden = nsz.calls().len();
    home.eden_version("v0.2.1");
    let old = home.download("Game [0100BBBB00000800][v65536].nsz", &bytes);
    let decompressed = home.import(nsz.options(), &old);

    assert!(matches!(kept.as_slice(), [Found::Imported(_)]), "{kept:?}");
    assert_eq!(calls_for_new_eden, 0, "Eden 0.2.2-rc0 reads it as it is");
    assert!(
        matches!(decompressed.as_slice(), [Found::Imported(_)]),
        "{decompressed:?}"
    );
    assert_eq!(nsz.calls().len(), 1, "Eden 0.2.1 does not");
    assert_eq!(
        home.names("eden-content"),
        [
            "Game [0100AAAA00000800][v65536].nsz",
            "Game [0100BBBB00000800][v65536].nsp"
        ]
    );
}

#[test]
fn eden_one_release_short_of_0_2_2_rc0_decompresses_with_the_keys_folder_in_the_call() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    let path = home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, true));

    let found = home.import(nsz.options(), &path);

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    let calls = nsz.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let keys = home.path(".local/share/eden/keys");
    assert!(calls[0].starts_with("-D -o "), "{calls:?}");
    assert!(
        calls[0].ends_with(&format!(" --keys {} {}", keys.display(), path.display())),
        "{calls:?}"
    );
    assert_eq!(nsz_names(&home, "eden-content"), [format!("{UPDATE}.nsp")]);
    assert!(
        path.exists(),
        "the compressed source stays for the pass to trash"
    );
    assert!(
        home.names("Downloads/switch")
            .iter()
            .all(|name| !name.starts_with('.')),
        "no scratch folder is left: {:?}",
        home.names("Downloads/switch")
    );
}

#[test]
fn a_base_nsz_is_decompressed_unless_es_de_lists_it_too_and_eden_reads_it() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    let bytes = switch::nsz(None, true);
    home.eden_version("v0.2.2-rc0");

    let not_listed = home.import(
        nsz.options(),
        &home.download(&format!("{BASE}.nsz"), &bytes),
    );
    home.esde_lists_compressed();
    let listed = home.import(
        nsz.options(),
        &home.download("Other [0100BBBB00000000][v0].nsz", &bytes),
    );

    assert!(
        matches!(not_listed.as_slice(), [Found::Imported(_)]),
        "{not_listed:?}"
    );
    assert!(
        matches!(listed.as_slice(), [Found::Imported(_)]),
        "{listed:?}"
    );
    assert_eq!(
        home.names("roms/switch"),
        [
            "Game [0100AAAA00000000][v0].nsp",
            "Other [0100BBBB00000000][v0].nsz"
        ]
    );
    assert_eq!(nsz.calls().len(), 1, "only the one ES-DE does not list");
}

#[test]
fn a_base_xcz_follows_the_same_rule_and_comes_out_as_an_xci() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(
        tools.path(),
        &Behaviour::Makes("xci", &switch::xci_game(true)),
    );
    home.eden_version("v0.2.2-rc0");

    let found = home.import(
        nsz.options(),
        &home.download("Game.xcz", &switch::xcz(true)),
    );

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("roms/switch"), ["Game.xci"]);
}

#[test]
fn a_solid_nsz_is_always_decompressed() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    home.eden_version("v0.2.2");
    home.esde_lists_compressed();

    let base = home.import(
        nsz.options(),
        &home.download(&format!("{BASE}.nsz"), &switch::nsz(None, false)),
    );
    let update = home.import(
        nsz.options(),
        &home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, false)),
    );

    assert!(matches!(base.as_slice(), [Found::Imported(_)]), "{base:?}");
    assert!(
        matches!(update.as_slice(), [Found::Imported(_)]),
        "{update:?}"
    );
    assert_eq!(nsz.calls().len(), 2);
    assert_eq!(home.names("roms/switch"), [format!("{BASE}.nsp")]);
}

#[test]
fn an_eden_whose_version_cannot_be_read_counts_as_not_reading_them() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    std::fs::remove_file(home.path("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml"))
        .expect("remove");

    let found = home.import(
        nsz.options(),
        &home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, true)),
    );

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(nsz.calls().len(), 1);
}

#[test]
fn without_nsz_a_file_that_needs_it_fails_naming_the_tool_and_the_library_is_untouched() {
    let home = SwitchHome::new();
    let path = home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, true));

    let found = home.import(support::switch::options(), &path);

    let why = reason(&found);
    assert!(why.contains("nsz"), "{why}");
    assert!(!why.contains("http"), "no download link: {why}");
    assert!(home.names("eden-content").is_empty());
    assert!(path.exists());
}

#[test]
fn a_base_nsz_that_needs_no_decompressing_does_not_need_nsz_either() {
    let home = SwitchHome::new();
    home.eden_version("v0.2.2-rc0");
    home.esde_lists_compressed();

    let found = home.import(
        support::switch::options(),
        &home.download(&format!("{BASE}.nsz"), &switch::nsz(None, true)),
    );

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("roms/switch"), [format!("{BASE}.nsz")]);
}

#[test]
fn an_nsz_that_fails_fails_the_file_with_what_it_said_and_leaves_no_scratch() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Fails("prod.keys not found"));
    let path = home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, true));

    let found = home.import(nsz.options(), &path);

    let why = reason(&found);
    assert!(why.contains("nsz failed: prod.keys not found"), "{why}");
    assert!(home.names("eden-content").is_empty());
    assert_eq!(
        home.names("Downloads/switch").len(),
        1,
        "no scratch folder is left"
    );
}

#[test]
fn an_nsz_that_makes_no_nsp_or_xci_fails_the_file() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Nothing);
    let path = home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, true));

    let found = home.import(nsz.options(), &path);

    assert!(
        reason(&found).contains("nsz produced no .nsp or .xci file"),
        "{found:?}"
    );
    assert!(home.names("eden-content").is_empty());
}

#[test]
fn a_file_already_in_the_library_is_not_decompressed() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    home.write("roms/switch/Game [0100AAAA00000000][v0].nsp", "held");

    let found = home.import(
        nsz.options(),
        &home.download(&format!("{BASE}.nsz"), &switch::nsz(None, true)),
    );

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert!(nsz.calls().is_empty());
}

#[test]
fn a_base_nsz_with_no_title_id_is_judged_by_what_nsz_made() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let made = switch::nsp(None);
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &made));
    std::fs::write(home.path("roms/switch/Game.nsp"), &made).expect("write");

    let found = home.import(
        nsz.options(),
        &home.download("Game.nsz", &switch::nsz(None, true)),
    );

    assert!(
        matches!(found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("roms/switch"), ["Game.nsp"]);
    assert_eq!(
        home.names("Downloads/switch")
            .iter()
            .filter(|n| n.starts_with('.'))
            .count(),
        0
    );
}

#[test]
fn without_eden_nsz_is_not_given_a_keys_folder() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Makes("nsp", &switch::nsp(None)));
    home.without_eden();

    let found = home.import(
        nsz.options(),
        &home.download("Game.nsz", &switch::nsz(None, true)),
    );

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert!(!nsz.calls()[0].contains("--keys"), "{:?}", nsz.calls());
}

#[test]
fn an_interruption_stops_nsz_and_leaves_no_scratch_and_the_source_where_it_was() {
    let home = SwitchHome::new();
    let tools = tempfile::tempdir().expect("dir");
    let nsz = fake_nsz(tools.path(), &Behaviour::Hangs);
    let path = home.download(&format!("{UPDATE}.nsz"), &switch::nsz(None, true));
    let asked = std::cell::Cell::new(0);
    let interrupted = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };

    let found = emukeep_core::import::pass::Importer::import(
        &home.importer(nsz.options()),
        &path,
        "title",
        &interrupted,
    );

    assert_eq!(found, [Found::Interrupted]);
    assert!(path.exists());
    assert_eq!(
        home.names("Downloads/switch").len(),
        1,
        "no scratch folder is left"
    );
    assert!(home.names("eden-content").is_empty());
}
