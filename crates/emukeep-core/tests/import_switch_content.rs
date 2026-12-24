//! Updates and DLC: told by a title id ending `800` or anything else but `000`, placed in the first
//! external content folder of Eden's config, and kept only as the newest version unless asked.

mod support;

use std::path::PathBuf;

use emukeep_core::import::pass::Found;
use emukeep_core::import::switch::Options;
use emukeep_testkit::switch;
use support::switch::{SwitchHome, options};

const UPDATE: &str = "Game [0100AAAA00000800]";
const DLC: &str = "Game DLC [0100AAAA00001001]";

fn keeping_old() -> Options {
    Options {
        keep_old_updates: true,
        ..options()
    }
}

fn held(home: &SwitchHome, name: &str) -> PathBuf {
    home.write(&format!("eden-content/{name}"), "held");
    home.path(&format!("eden-content/{name}"))
}

fn reason(found: &[Found]) -> String {
    match found {
        [Found::Failed { reason, .. }] => reason.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_update_goes_to_the_first_external_content_folder_and_a_dlc_too() {
    let home = SwitchHome::new();
    home.content_folders(&[&home.path("first"), &home.path("second")]);
    std::fs::create_dir_all(home.path("first")).expect("folder");
    let update = home.download(&format!("{UPDATE}[v65536].nsp"), &switch::nsp(None));
    let dlc = home.download(&format!("{DLC}[v0].nsp"), &switch::nsp(None));

    let found = [
        home.import(options(), &update),
        home.import(options(), &dlc),
    ]
    .concat();

    assert!(
        matches!(found.as_slice(), [Found::Imported(_), Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(
        home.names("first"),
        [format!("{DLC}[v0].nsp"), format!("{UPDATE}[v65536].nsp")]
    );
    assert!(home.names("second").is_empty() && !home.path("second").exists());
    assert!(home.names("roms/switch").is_empty());
}

#[test]
fn the_title_id_of_an_update_named_without_one_is_read_from_its_ticket() {
    let home = SwitchHome::new();
    let path = home.download(
        "Renamed [v65536].nsp",
        &switch::nsp(Some("0100AAAA00000800")),
    );

    home.import(options(), &path);

    assert_eq!(home.names("eden-content"), ["Renamed [v65536].nsp"]);
    assert!(home.names("roms/switch").is_empty());
}

#[test]
fn with_no_external_content_folder_an_update_fails_and_a_base_game_still_imports() {
    let home = SwitchHome::new();
    home.content_folders(&[]);
    let update = home.download(&format!("{UPDATE}[v1].nsp"), &switch::nsp(None));
    let base = home.download("Game [0100AAAA00000000].nsp", &switch::nsp(None));

    let failed = home.import(options(), &update);
    let imported = home.import(options(), &base);

    assert!(
        reason(&failed)
            .contains("add one in Eden's Settings \u{2192} General \u{2192} External Content"),
        "{failed:?}"
    );
    assert!(update.exists());
    assert!(
        matches!(imported.as_slice(), [Found::Imported(_)]),
        "{imported:?}"
    );
}

#[test]
fn emukeep_never_writes_edens_config() {
    let home = SwitchHome::new();
    let config = home.path(".config/eden/qt-config.ini");
    let before = std::fs::read(&config).expect("read");
    let update = home.download(&format!("{UPDATE}[v1].nsp"), &switch::nsp(None));
    let dlc = home.download(&format!("{DLC}[v0].nsp"), &switch::nsp(None));

    home.import(options(), &update);
    home.import(options(), &dlc);

    assert_eq!(std::fs::read(&config).expect("read"), before);
    assert!(!home.path(".config/eden/qt-config.ini.bak").exists());
}

#[test]
fn an_update_fails_when_eden_or_its_content_folder_is_not_there() {
    let home = SwitchHome::new();
    let update = home.download(&format!("{UPDATE}[v1].nsp"), &switch::nsp(None));
    std::fs::remove_dir(home.path("eden-content")).expect("remove");

    let no_folder = home.import(options(), &update);
    home.without_eden();
    let no_eden = home.import(options(), &update);

    assert!(reason(&no_folder).contains("eden-content"), "{no_folder:?}");
    assert!(reason(&no_folder).contains("not found"), "{no_folder:?}");
    assert!(
        reason(&no_eden).contains("Eden was not found"),
        "{no_eden:?}"
    );
}

#[test]
fn a_newer_update_replaces_the_installed_one_and_the_old_one_is_handed_back_for_the_trash() {
    let home = SwitchHome::new();
    let old = held(&home, &format!("{UPDATE}[v65536].nsp"));
    let update = home.download(&format!("{UPDATE}[v131072].nsp"), &switch::nsp(None));

    let found = home.import(options(), &update);

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(matches!(&found[0], Found::Imported(_)), "{found:?}");
    assert!(
        matches!(&found[1], Found::Superseded { path, .. } if path == &old),
        "{found:?}"
    );
    assert!(
        home.path(&format!("eden-content/{UPDATE}[v131072].nsp"))
            .exists()
    );
}

#[test]
fn an_update_older_than_or_the_same_as_the_installed_one_is_already_in_the_library() {
    let home = SwitchHome::new();
    held(&home, &format!("{UPDATE}[v131072].nsp"));
    let older = home.download(&format!("{UPDATE}[v65536].nsp"), &switch::nsp(None));
    let same = home.download(&format!("{UPDATE}[v131072] copy.nsp"), &switch::nsp(None));

    let older_found = home.import(options(), &older);
    let same_found = home.import(options(), &same);

    assert!(
        matches!(older_found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{older_found:?}"
    );
    assert!(
        matches!(same_found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{same_found:?}"
    );
    assert_eq!(
        home.names("eden-content"),
        [format!("{UPDATE}[v131072].nsp")]
    );
}

#[test]
fn one_version_newer_replaces_and_one_version_older_does_not() {
    let home = SwitchHome::new();
    held(&home, &format!("{UPDATE}[v100].nsp"));

    let newer = home.import(
        options(),
        &home.download(&format!("{UPDATE}[v101].nsp"), &switch::nsp(None)),
    );
    let older = home.import(
        options(),
        &home.download(&format!("{UPDATE}[v100].nsp"), &switch::nsp(None)),
    );

    assert!(
        matches!(
            newer.as_slice(),
            [Found::Imported(_), Found::Superseded { .. }]
        ),
        "{newer:?}"
    );
    assert!(
        matches!(older.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{older:?}"
    );
}

#[test]
fn an_update_with_no_version_keeps_both_files_and_warns() {
    let home = SwitchHome::new();
    held(&home, &format!("{UPDATE}[v65536].nsp"));
    let update = home.download(&format!("{UPDATE}.nsp"), &switch::nsp(None));

    let found = home.import(options(), &update);

    assert!(matches!(&found[0], Found::Imported(_)), "{found:?}");
    assert!(
        matches!(&found[1], Found::Warning(text) if text.contains("version")),
        "{found:?}"
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(home.names("eden-content").len(), 2);
}

#[test]
fn an_update_with_no_version_and_no_installed_one_needs_no_warning() {
    let home = SwitchHome::new();
    let update = home.download(&format!("{UPDATE}.nsp"), &switch::nsp(None));

    let found = home.import(options(), &update);

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
}

#[test]
fn an_installed_update_with_no_version_is_kept_and_warned_about() {
    let home = SwitchHome::new();
    let unknown = held(&home, &format!("{UPDATE}.nsp"));
    let update = home.download(&format!("{UPDATE}[v65536].nsp"), &switch::nsp(None));

    let found = home.import(options(), &update);

    assert!(matches!(&found[0], Found::Imported(_)), "{found:?}");
    assert!(
        matches!(&found[1], Found::Warning(text) if text.contains("version")),
        "{found:?}"
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(unknown.exists());
}

#[test]
fn keep_old_updates_keeps_every_version_but_still_skips_one_it_already_has() {
    let home = SwitchHome::new();
    held(&home, &format!("{UPDATE}[v131072].nsp"));
    let older = home.download(&format!("{UPDATE}[v65536].nsp"), &switch::nsp(None));
    let newer = home.download(&format!("{UPDATE}[v196608].nsp"), &switch::nsp(None));
    let same = home.download(&format!("{UPDATE}[v131072] again.nsp"), &switch::nsp(None));

    let found = [
        home.import(keeping_old(), &older),
        home.import(keeping_old(), &newer),
        home.import(keeping_old(), &same),
    ]
    .concat();

    assert!(
        matches!(
            found.as_slice(),
            [
                Found::Imported(_),
                Found::Imported(_),
                Found::AlreadyInLibrary(_)
            ]
        ),
        "{found:?}"
    );
    assert_eq!(home.names("eden-content").len(), 3);
}

#[test]
fn a_dlc_is_already_in_the_library_when_its_title_id_and_version_are() {
    let home = SwitchHome::new();
    held(&home, &format!("{DLC}[v0].nsp"));
    let same = home.download(&format!("{DLC} copy[v0].nsp"), &switch::nsp(None));
    let other_version = home.download(&format!("{DLC}[v65536].nsp"), &switch::nsp(None));

    let same_found = home.import(options(), &same);
    let other_found = home.import(options(), &other_version);

    assert!(
        matches!(same_found.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{same_found:?}"
    );
    assert!(
        matches!(other_found.as_slice(), [Found::Imported(_)]),
        "{other_found:?}"
    );
}

#[test]
fn a_dlc_of_another_title_is_not_the_same_dlc() {
    let home = SwitchHome::new();
    held(&home, "Other DLC [0100AAAA00001002][v0].nsp");
    let dlc = home.download(&format!("{DLC}[v0].nsp"), &switch::nsp(None));

    let found = home.import(options(), &dlc);

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
}

#[test]
fn a_name_that_is_taken_in_the_content_folder_by_another_title_gets_a_number() {
    let home = SwitchHome::new();
    std::fs::write(
        home.path("eden-content/Pack.nsp"),
        switch::nsp(Some("0100AAAA00001002")),
    )
    .expect("write");
    let other = home.download("Pack.nsp", &switch::nsp(Some("0100AAAA00001001")));

    let found = home.import(options(), &other);

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(home.names("eden-content"), ["Pack (2).nsp", "Pack.nsp"]);
}

#[test]
fn a_truncated_update_fails_before_anything_is_placed() {
    let home = SwitchHome::new();
    let whole = switch::nsp(None);
    let update = home.download(&format!("{UPDATE}[v1].nsp"), &whole[..whole.len() - 1]);

    let found = home.import(options(), &update);

    assert!(
        reason(&found).contains("past the end of the file"),
        "{found:?}"
    );
    assert!(home.names("eden-content").is_empty());
}

#[test]
fn a_content_folder_with_a_part_that_cannot_be_read_fails_the_update_rather_than_passing_it_over() {
    let home = SwitchHome::new();
    let locked = home.path("eden-content/locked");
    std::fs::create_dir_all(&locked).expect("folder");
    home.write(
        &format!("eden-content/locked/{UPDATE}[v131072].nsp"),
        "held",
    );
    let update = home.download(&format!("{UPDATE}[v65536].nsp"), &switch::nsp(None));
    emukeep_testkit::lock_folder(&locked);

    let found = home.import(options(), &update);

    emukeep_testkit::reopen_folder(&locked);
    let reason = reason(&found);
    assert!(
        reason.contains("cannot be read") && reason.contains("locked"),
        "{reason}"
    );
    assert!(update.exists(), "the source stays where it was");
    assert_eq!(home.names("eden-content"), ["locked"]);
}

#[test]
fn a_title_id_outside_brackets_tells_an_update_as_launch_reads_it() {
    let home = SwitchHome::new();
    let update = home.download("Game 0100AAAA00000800 v131072.xci", &switch::xci_game(true));

    let found = home.import(options(), &update);

    assert!(
        matches!(found.as_slice(), [Found::Imported(_)]),
        "{found:?}"
    );
    assert_eq!(
        home.names("eden-content"),
        ["Game 0100AAAA00000800 v131072.xci"]
    );
    assert!(home.names("roms/switch").is_empty());
}
