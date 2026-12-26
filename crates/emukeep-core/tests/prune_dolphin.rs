//! `prune` on Dolphin: a game's key is redundant only when removing it leaves the value Dolphin
//! reads, judged through the global config and the `GameSettings` Dolphin ships.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::contract::FakeProcesses;
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const GAME: &str = ".local/share/dolphin-emu/GameSettings/GM4E01.ini";
const SYS: &str = "usr/share/dolphin-emu/sys/GameSettings/GM4E01.ini";

fn kept(fixture: &Fixture) -> Kept {
    Kept::in_dir(&fixture.home.path().join("backups"))
}

fn dry(fixture: &Fixture) -> Report {
    run(
        fixture,
        &registry(fixture),
        &["dolphin"],
        false,
        &kept(fixture),
    )
}

/// The keys listed as redundant in the game's file, as `section.key`.
fn redundant(report: &Report) -> Vec<String> {
    report.targets[0]
        .files
        .iter()
        .flat_map(|file| &file.redundant)
        .map(|r| format!("{}.{}", r.key.section.as_deref().unwrap_or(""), r.key.key))
        .collect()
}

fn missing(report: &Report) -> Vec<String> {
    report.targets[0]
        .files
        .iter()
        .flat_map(|file| &file.missing)
        .map(|m| format!("{}={}", m.key.key, m.profile))
        .collect()
}

#[test]
fn a_key_equal_to_the_global_value_is_redundant() {
    let fixture = machine("dolphin-native", "dolphin", "");
    // `CPUThread` is True in Dolphin.ini, `InternalResolution` is 3 in GFX.ini.
    write(
        &fixture,
        GAME,
        "[Core]\nCPUThread = True\nMMU = True\n[Video_Settings]\nInternalResolution = 3\n",
    );

    let report = dry(&fixture);

    assert_eq!(
        redundant(&report),
        ["Core.CPUThread", "Video_Settings.InternalResolution"]
    );
    assert_eq!(report.targets[0].status, Status::Written);
}

#[test]
fn a_key_equal_to_the_global_value_is_kept_when_a_shipped_default_under_it_differs() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "[Core]\nCPUThread = True\n");
    write(&fixture, SYS, "[Core]\nCPUThread = False\n");

    let report = dry(&fixture);

    assert_eq!(redundant(&report), Vec::<String>::new());
    assert_eq!(report.targets[0].status, Status::Unchanged);
}

#[test]
fn a_key_equal_to_the_value_the_shipped_default_holds_is_redundant() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "[Core]\nMMU = True\nCPUThread = False\n");
    // The shipped file wins over Dolphin.ini, which holds MMU = False.
    write(&fixture, SYS, "[Core]\nMMU = True\nCPUThread = False\n");

    let report = dry(&fixture);

    // CPUThread = False differs from Dolphin.ini's but equals the shipped one: it is what is read.
    assert_eq!(redundant(&report), ["Core.MMU", "Core.CPUThread"]);
}

#[test]
fn a_key_no_layer_holds_is_kept_for_dolphins_own_default_is_not_known() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(
        &fixture,
        GAME,
        "[Core]\nNoSuchSetting = 1\n[Video_Hacks]\nNoSuchHack = True\n",
    );

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn every_key_is_kept_when_the_shipped_defaults_cannot_be_read() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "[Core]\nCPUThread = True\n");
    fs::remove_dir_all(
        fixture
            .home
            .path()
            .join("usr/share/dolphin-emu/sys/GameSettings"),
    )
    .expect("remove the shipped defaults");

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_key_dolphin_reads_from_somewhere_else_is_kept() {
    let fixture = machine("dolphin-native", "dolphin", "");
    // A game's `ProgressiveScan` is the console's setting in SYSCONF, not Dolphin.ini's.
    write(&fixture, GAME, "[Core]\nProgressiveScan = True\n");
    write(
        &fixture,
        ".config/dolphin-emu/Dolphin.ini",
        "[Core]\nProgressiveScan = True\n",
    );

    assert_eq!(redundant(&dry(&fixture)), Vec::<String>::new());
}

#[test]
fn a_reference_to_a_profile_that_is_not_there_is_listed_and_one_that_is_is_not() {
    let fixture = machine("dolphin-native", "dolphin", "");
    // The fixture holds Profiles/Wiimote/Wii_classic_controller.ini and GCPad/GC_xbox_layout.ini.
    write(
        &fixture,
        GAME,
        "[Controls]\nWiimoteProfile1 = classic\nWiimoteProfile2 = Wii_classic_controller\n\
         PadProfile1 = GC_xbox_layout\nPadProfile2 = GC_gone\n",
    );

    let report = dry(&fixture);

    assert_eq!(
        missing(&report),
        ["WiimoteProfile1=classic", "PadProfile2=GC_gone"]
    );
}

#[test]
fn a_key_the_intent_sets_for_the_game_is_never_listed_and_a_pinned_missing_reference_is_kept() {
    let fixture = machine(
        "dolphin-native",
        "dolphin",
        "[game.GM4E01.\"GameSettings.ini\".Core]\nCPUThread = true\n\
         [game.GM4E01.\"GameSettings.ini\".Controls]\nWiimoteProfile1 = \"classic\"\n",
    );
    write(
        &fixture,
        GAME,
        "[Core]\nCPUThread = True\n[Controls]\nWiimoteProfile1 = classic\nWiimoteProfile2 = paper\n",
    );
    let backups = kept(&fixture);

    let report = run(&fixture, &registry(&fixture), &["dolphin"], true, &backups);

    let files = &report.targets[0].files;
    assert_eq!(redundant(&report), Vec::<String>::new());
    let pinned: Vec<_> = files[0]
        .missing
        .iter()
        .map(|m| (&*m.profile, m.pinned))
        .collect();
    assert_eq!(pinned, [("classic", true), ("paper", false)]);
    let text = fixture.home.read(GAME);
    assert!(text.contains("WiimoteProfile1 = classic"), "{text}");
    assert!(!text.contains("WiimoteProfile2"), "{text}");
    assert!(text.contains("CPUThread = True"), "{text}");
}

#[test]
fn a_file_with_no_key_left_is_deleted_and_the_others_keep_their_bytes() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "# a note\n[Core]\nCPUThread = True\n");
    let other = ".local/share/dolphin-emu/GameSettings/GM8E01.ini";
    let kept_bytes =
        "# another\r\n[Core]\r\nCPUThread = True\r\nMMU = True\r\n\r\n[Gecko_Enabled]\r\n$Code\r\n";
    write(&fixture, other, kept_bytes);

    let report = run(
        &fixture,
        &registry(&fixture),
        &["dolphin"],
        true,
        &kept(&fixture),
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(!fixture.home.path().join(GAME).exists());
    assert_eq!(
        fixture.home.read(other),
        "# another\r\n[Core]\r\nMMU = True\r\n\r\n[Gecko_Enabled]\r\n$Code\r\n"
    );
}

#[test]
fn a_file_that_still_holds_a_code_is_not_deleted() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(
        &fixture,
        GAME,
        "[Core]\nCPUThread = True\n[Gecko_Enabled]\n$Code\n[Gecko]\n$Code\n04000000 00000001\n",
    );

    run(
        &fixture,
        &registry(&fixture),
        &["dolphin"],
        true,
        &kept(&fixture),
    );

    assert_eq!(
        fixture.home.read(GAME),
        "[Core]\n[Gecko_Enabled]\n$Code\n[Gecko]\n$Code\n04000000 00000001\n"
    );
}

#[test]
fn a_dry_run_writes_nothing_and_leaves_every_modification_time() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "[Core]\nCPUThread = True\n");
    let before = support::doctor::snapshot(fixture.home.path());
    let modified = fs::metadata(fixture.home.path().join(GAME))
        .and_then(|meta| meta.modified())
        .expect("a modification time");

    let report = dry(&fixture);

    assert_eq!(report.targets[0].status, Status::Written);
    assert_eq!(report.backups, None);
    assert_eq!(support::doctor::snapshot(fixture.home.path()), before);
    let after = fs::metadata(fixture.home.path().join(GAME))
        .and_then(|meta| meta.modified())
        .expect("a modification time");
    assert_eq!(after, modified);
}

#[test]
fn apply_copies_each_file_it_changes_to_the_backups_first() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "[Core]\nCPUThread = True\nMMU = True\n");
    let backups = kept(&fixture);

    let report = run(&fixture, &registry(&fixture), &["dolphin"], true, &backups);

    assert_eq!(report.backups.as_deref(), Some(backups.folder_path()));
    let path = fixture.home.path().join(GAME);
    assert_eq!(
        fs::read_to_string(backups.copy_of(&path)).expect("the copy"),
        "[Core]\nCPUThread = True\nMMU = True\n"
    );
    assert_eq!(fixture.home.read(GAME), "[Core]\nMMU = True\n");
}

#[test]
fn a_file_whose_backup_fails_is_not_changed() {
    let fixture = machine("dolphin-native", "dolphin", "");
    write(&fixture, GAME, "[Core]\nCPUThread = True\n");
    let mut backups = kept(&fixture);
    backups.fail = true;

    let report = run(&fixture, &registry(&fixture), &["dolphin"], true, &backups);

    assert_ne!(report.targets[0].status, Status::Written);
    assert!(!report.succeeded());
    assert_eq!(fixture.home.read(GAME), "[Core]\nCPUThread = True\n");
}

#[test]
fn apply_refuses_a_running_emulator_but_a_dry_run_works() {
    let mut fixture = machine("dolphin-native", "dolphin", "");
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["dolphin-emu"],
        flatpak: vec![],
    });
    write(&fixture, GAME, "[Core]\nCPUThread = True\n");

    let dry_run = dry(&fixture);
    let applied = run(
        &fixture,
        &registry(&fixture),
        &["dolphin"],
        true,
        &kept(&fixture),
    );

    assert_eq!(dry_run.targets[0].status, Status::Written);
    assert_eq!(applied.targets[0].status, Status::Refused);
    assert_eq!(
        applied.targets[0].reason.as_deref(),
        Some(
            "dolphin is running: close it first, as it would overwrite what prune writes when it exits"
        )
    );
    assert!(!applied.succeeded());
    assert_eq!(fixture.home.read(GAME), "[Core]\nCPUThread = True\n");
}

#[test]
fn a_deleted_file_kept_as_a_link_is_put_back_as_the_link_when_a_later_change_fails() {
    use std::os::unix::fs::symlink;
    let fixture = machine("dolphin-native", "dolphin", "");
    let home = fixture.home.path();
    let settings = home.join(".local/share/dolphin-emu/GameSettings");
    fs::create_dir_all(&settings).unwrap();
    // The first game's file is a link to a card; with no key left it is deleted.
    write(&fixture, "sd/GAAE01.ini", "[Core]\nCPUThread = True\n");
    symlink(home.join("sd/GAAE01.ini"), settings.join("GAAE01.ini")).unwrap();
    // The second is saved through its link into a folder that cannot be written, so it fails.
    write(
        &fixture,
        "ro/GZZE01.ini",
        "[Core]\nCPUThread = True\nMMU = True\n",
    );
    symlink(home.join("ro/GZZE01.ini"), settings.join("GZZE01.ini")).unwrap();
    emukeep_testkit::close_folder(&home.join("ro"));

    let report = run(
        &fixture,
        &registry(&fixture),
        &["dolphin"],
        true,
        &kept(&fixture),
    );
    emukeep_testkit::reopen_folder(&home.join("ro"));

    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    let first = settings.join("GAAE01.ini");
    assert!(
        fs::symlink_metadata(&first)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link was put back as a plain file"
    );
    assert_eq!(
        fixture.home.read("sd/GAAE01.ini"),
        "[Core]\nCPUThread = True\n"
    );
}
