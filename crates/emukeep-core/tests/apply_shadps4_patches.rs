//! `apply` on the shadPS4 patches fixture home (an excerpt of the Bloodborne patch file of
//! shadPS4's patch repository): a patch turned on for a game is `isEnabled="true"` in the file
//! the folder's `files.json` lists for its serial and every other patch of the file is off, a
//! placed file is listed in the index, and nothing else in the file changes.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run};
use support::contract::FakeProcesses;
use support::doctor::Fixture;

const DATA: &str = ".local/share/shadPS4";
const XML: &str = ".local/share/shadPS4/patches/shadPS4/Bloodborne.xml";
const INDEX: &str = ".local/share/shadPS4/patches/shadPS4/files.json";
const SKIP: &str = "Skip Intro + warning message";
const SSR: &str = "Enable Screen Space Reflections (READ NOTE)";
const TEXT: &str = "50% Text scale";
const GAME: &str = "CUSA00207";

fn shadps4(toml: &str) -> Fixture {
    let fixture = machine("shadps4-patches", "shadps4", toml);
    let image = fixture.home.path().join("Applications/Shadps4-qt.AppImage");
    fs::create_dir_all(image.parent().expect("a parent")).expect("dirs");
    fs::write(image, "").expect("write the AppImage stand-in");
    fixture
}

fn apply(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

/// The file with the `isEnabled` attributes taken out, which is what the shipped file is.
fn without_the_attribute(text: &str) -> String {
    text.replace(" isEnabled=\"true\"", "")
        .replace(" isEnabled=\"false\"", "")
}

#[test]
fn the_patch_named_is_on_the_others_are_off_and_the_rest_of_the_file_is_as_shipped() {
    let fixture = shadps4(&format!(
        "[game.{GAME}]\nenable = [\"{SSR}\", \"{TEXT}\"]\n"
    ));
    let shipped = fixture.home.read(XML);
    // The fixture folder has no index yet: a shipped file is listed with it.
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Bloodborne.xml\": [\"CUSA00207\", \"CUSA03173\"]}\n",
    )
    .expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let written = fixture.home.read(XML);
    assert_eq!(
        written.matches("isEnabled=\"true\"").count(),
        2,
        "{written}"
    );
    assert_eq!(
        written.matches("isEnabled=\"false\"").count(),
        3,
        "{written}"
    );
    assert_eq!(without_the_attribute(&written), shipped);
    // The file is Bloodborne's for every region: the regions the intent does not name get the
    // same patches, and the run says so.
    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("CUSA00208, CUSA00299")
            && warnings[0].contains("CUSA03173")
            && !warnings[0].contains("CUSA00207,")
            && warnings[0].contains("get the patches of CUSA00207"),
        "{warnings:?}"
    );
    let again = apply(&fixture);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_file_that_lists_only_the_games_the_intent_names_warns_of_nothing() {
    let fixture = shadps4(&format!(
        "[game.{GAME}]\nenable = [\"{TEXT}\"]\nplace = [\"Mine/Bloodborne.xml\"]\n"
    ));
    let shipped = fixture.home.read(XML);
    let start = shipped.find("<TitleID>").expect("a TitleID list");
    let end = shipped.find("</TitleID>").expect("its end");
    let own = format!(
        "{}<TitleID>\n        <ID>{GAME}</ID>\n    {}",
        &shipped[..start],
        &shipped[end..]
    );
    fixture.intent_file("files/Mine/Bloodborne.xml", &own);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(report.targets[0].warnings, Vec::<String>::new());
}

#[test]
fn an_index_entry_whose_file_is_not_there_names_no_patch() {
    let fixture = shadps4(&format!("[game.{GAME}]\nenable = [\"{SKIP}\"]\n"));
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Other.xml\": [\"CUSA00207\"]}\n",
    )
    .expect("write");
    let shipped = fixture.home.read(XML);

    let report = apply(&fixture);

    // `Other.xml` is listed for the game but is not there: no file lists the name.
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(fixture.home.read(XML), shipped);
}

#[test]
fn a_name_the_games_file_lacks_is_refused_naming_the_game() {
    let fixture = shadps4(&format!("[game.{GAME}]\nenable = [\"No such patch\"]\n"));
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Bloodborne.xml\": [\"CUSA00207\"]}\n",
    )
    .expect("write");
    let shipped = fixture.home.read(XML);

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains(GAME) && reason.contains("No such patch"),
        "{reason}"
    );
    assert_eq!(fixture.home.read(XML), shipped);
}

#[test]
fn a_name_in_more_than_one_patch_folder_is_refused() {
    let fixture = shadps4(&format!("[game.{GAME}]\nenable = [\"{SKIP}\"]\n"));
    let home = fixture.home.path();
    fs::write(home.join(INDEX), "{\"Bloodborne.xml\": [\"CUSA00207\"]}\n").expect("write");
    let other = home.join(DATA).join("patches/Other");
    fs::create_dir_all(&other).expect("dirs");
    fs::copy(home.join(XML), other.join("Bloodborne.xml")).expect("copy");
    fs::write(
        other.join("files.json"),
        "{\"Bloodborne.xml\": [\"CUSA00207\"]}\n",
    )
    .expect("write");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(reason.contains("more than one patch folder"), "{reason}");
}

#[test]
fn a_serial_two_files_of_one_index_list_is_refused() {
    let fixture = shadps4(&format!("[game.{GAME}]\nenable = [\"{SKIP}\"]\n"));
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Bloodborne.xml\": [\"CUSA00207\"], \"Second.xml\": [\"CUSA00207\"]}\n",
    )
    .expect("write");

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("files.json") && reason.contains(GAME),
        "{reason}"
    );
}

#[test]
fn two_games_that_share_a_file_and_want_different_patches_are_refused() {
    let fixture = shadps4(&format!(
        "[game.CUSA00207]\nenable = [\"{SKIP}\"]\n[game.CUSA03173]\nenable = [\"{TEXT}\"]\n"
    ));
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Bloodborne.xml\": [\"CUSA00207\", \"CUSA03173\"]}\n",
    )
    .expect("write");
    let shipped = fixture.home.read(XML);

    let report = apply(&fixture);

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Refused, "{report:?}");
    let reason = outcome.reason.as_deref().expect("a reason");
    assert!(
        reason.contains("CUSA00207") && reason.contains("CUSA03173"),
        "{reason}"
    );
    assert_eq!(fixture.home.read(XML), shipped);
}

#[test]
fn two_games_that_share_a_file_and_want_the_same_patches_are_written() {
    let fixture = shadps4(&format!(
        "[game.CUSA00207]\nenable = [\"{SKIP}\"]\n[game.CUSA03173]\nenable = [\"{SKIP}\"]\n"
    ));
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Bloodborne.xml\": [\"CUSA00207\", \"CUSA03173\"]}\n",
    )
    .expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(XML).matches("isEnabled=\"true\"").count(),
        1
    );
    // Both games named are left out of the warning; it is given once for the shared file.
    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains(
            "also lists CUSA00208, CUSA00299, CUSA00900, CUSA01363, CUSA03014, CUSA03023,"
        ),
        "{warnings:?}"
    );
}

#[test]
fn a_file_placed_from_files_goes_to_its_folder_and_is_listed_for_its_serials() {
    let fixture = shadps4(&format!(
        "[game.{GAME}]\nenable = [\"{TEXT}\"]\nplace = [\"Mine/Bloodborne.xml\"]\n"
    ));
    let shipped = fixture.home.read(XML);
    fixture.intent_file("files/Mine/Bloodborne.xml", &shipped);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let home = fixture.home.path();
    let placed =
        fs::read_to_string(home.join(DATA).join("patches/Mine/Bloodborne.xml")).expect("placed");
    assert_eq!(placed.matches("isEnabled=\"true\"").count(), 1, "{placed}");
    assert_eq!(without_the_attribute(&placed), shipped);
    let index = fs::read_to_string(home.join(DATA).join("patches/Mine/files.json")).expect("index");
    for serial in ["CUSA00207", "CUSA00208", "CUSA03173"] {
        assert!(index.contains(serial), "{index}");
    }
    assert!(index.contains("\"Bloodborne.xml\""), "{index}");
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn a_file_placed_and_enabled_from_in_one_game_has_its_other_patches_turned_off() {
    let fixture = shadps4(&format!(
        "[game.{GAME}]\nenable = [\"{TEXT}\"]\nplace = [\"Mine/Bloodborne.xml\"]\n"
    ));
    // The file as `files/` holds it has another patch on, which the intent does not name.
    let source = fixture.home.read(XML).replace(
        &format!("Name=\"{SKIP}\""),
        &format!("Name=\"{SKIP}\" isEnabled=\"true\""),
    );
    fixture.intent_file("files/Mine/Bloodborne.xml", &source);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let placed = fs::read_to_string(
        fixture
            .home
            .path()
            .join(DATA)
            .join("patches/Mine/Bloodborne.xml"),
    )
    .expect("placed");
    assert_eq!(placed.matches("isEnabled=\"true\"").count(), 1, "{placed}");
    assert_eq!(placed.matches("isEnabled=\"false\"").count(), 4, "{placed}");
    let at = placed.find(&format!("Name=\"{TEXT}\"")).expect("the patch");
    let block = placed[at..].split("</Metadata>").next().unwrap_or_default();
    assert!(block.contains("isEnabled=\"true\""), "{placed}");
    assert_eq!(apply(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn a_name_only_a_folder_on_disk_holds_is_enabled_there_beside_a_file_the_game_places() {
    let fixture = shadps4(&format!(
        "[game.{GAME}]\nenable = [\"{TEXT}\"]\nplace = [\"Mine/Bloodborne.xml\"]\n"
    ));
    let home = fixture.home.path();
    fs::write(home.join(INDEX), "{\"Bloodborne.xml\": [\"CUSA00207\"]}\n").expect("write");
    let shipped = fixture.home.read(XML);
    // The placed file has every patch but the one the intent enables.
    fixture.intent_file(
        "files/Mine/Bloodborne.xml",
        &shipped.replace(&format!("Name=\"{TEXT}\""), "Name=\"Another patch\""),
    );

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let on_disk = fixture.home.read(XML);
    assert_eq!(
        on_disk.matches("isEnabled=\"true\"").count(),
        1,
        "{on_disk}"
    );
    assert_eq!(without_the_attribute(&on_disk), shipped);
    let placed =
        fs::read_to_string(home.join(DATA).join("patches/Mine/Bloodborne.xml")).expect("placed");
    assert_eq!(placed.matches("isEnabled=\"true\"").count(), 0, "{placed}");
    assert_eq!(placed.matches("isEnabled=\"false\"").count(), 5, "{placed}");
}

#[test]
fn a_placed_file_keeps_the_other_entries_of_the_index_and_two_files_for_a_serial_are_refused() {
    let fixture = shadps4("place = [\"Mine/Bloodborne.xml\"]\n");
    let shipped = fixture.home.read(XML);
    fixture.intent_file("files/Mine/Bloodborne.xml", &shipped);
    let index = fixture
        .home
        .path()
        .join(DATA)
        .join("patches/Mine/files.json");
    fs::create_dir_all(index.parent().expect("a parent")).expect("dirs");
    fs::write(&index, "{\"Kept.xml\": [\"CUSA99999\"]}").expect("write");

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let written = fs::read_to_string(&index).expect("index");
    assert!(
        written.contains("Kept.xml") && written.contains("Bloodborne.xml"),
        "{written}"
    );

    fs::write(&index, "{\"Kept.xml\": [\"CUSA00207\"]}").expect("write");
    let refused = apply(&fixture);
    assert_eq!(refused.targets[0].status, Status::Refused, "{refused:?}");
}

#[test]
fn a_file_that_is_not_xml_or_has_no_folder_or_no_title_id_is_refused() {
    for (name, text) in [
        ("Mine/notes.txt", "x"),
        (
            "Bloodborne.xml",
            "<Patch><TitleID><ID>CUSA00207</ID></TitleID></Patch>",
        ),
        ("Mine/Empty.xml", "<Patch></Patch>"),
        ("Mine/Broken.xml", "<Patch>\n<TitleID>\n"),
    ] {
        let fixture = shadps4(&format!("place = [\"{name}\"]\n"));
        fixture.intent_file(&format!("files/{name}"), text);

        let report = apply(&fixture);

        assert_eq!(
            report.targets[0].status,
            Status::Refused,
            "{name}: {report:?}"
        );
    }
}

#[test]
fn enabling_with_no_game_is_refused() {
    let fixture = shadps4(&format!("enable = [\"{SKIP}\"]\n"));
    let shipped = fixture.home.read(XML);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(fixture.home.read(XML), shipped);
}

#[test]
fn a_running_shadps4_is_refused_and_nothing_is_written() {
    let mut fixture = shadps4(&format!("[game.{GAME}]\nenable = [\"{SKIP}\"]\n"));
    fs::write(
        fixture.home.path().join(INDEX),
        "{\"Bloodborne.xml\": [\"CUSA00207\"]}\n",
    )
    .expect("write");
    let shipped = fixture.home.read(XML);
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["shadps4"],
        flatpak: vec![],
    });

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(fixture.home.read(XML), shipped);
}

#[test]
fn a_file_placed_for_all_games_is_read_for_a_game_that_enables_from_it() {
    let fixture = shadps4(&format!(
        "place = [\"Mine/Bloodborne.xml\"]\n[game.{GAME}]\nenable = [\"{TEXT}\"]\n"
    ));
    let shipped = fixture.home.read(XML);
    fixture.intent_file("files/Mine/Bloodborne.xml", &shipped);

    let report = apply(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let placed = fixture
        .home
        .read(&format!("{DATA}/patches/Mine/Bloodborne.xml"));
    assert_eq!(placed.matches("isEnabled=\"true\"").count(), 1, "{placed}");
}
