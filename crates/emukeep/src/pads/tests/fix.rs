//! `pads --fix`: what it rewrites, refuses and puts back.

use super::*;

#[test]
fn fix_rewrites_the_drifted_id_and_every_other_byte_stays() {
    let machine = Machine1::cemu();
    let before = fs::read_to_string(machine.controller0()).expect("read");

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &FIX);

    assert_eq!(controller0_line(&report).change, Change::Done, "{report:?}");
    let expected = before.replace(&format!("0_{DS4_BLUETOOTH}"), &format!("0_{DS4_USB}"));
    assert_ne!(expected, before);
    assert_eq!(
        fs::read_to_string(machine.controller0()).expect("read"),
        expected
    );
    assert!(report.succeeded());
    let again = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &REPORT);
    assert!(matches!(
        controller0_line(&again).verdict,
        Some(emukeep_core::controllers::Verdict::Ok)
    ));
}

#[test]
fn a_running_target_is_refused_and_left_as_it_is() {
    let machine = Machine1::cemu();
    let before = fs::read(machine.controller0()).expect("read");

    let report = machine.pads(
        vec![ds4_usb()],
        &Processes(Some(vec!["Cemu"])),
        &nothing(),
        &FIX,
    );

    let Change::Refused(why) = &controller0_line(&report).change else {
        panic!("{report:?}");
    };
    assert!(why.contains("cemu is running"), "{why}");
    assert_eq!(fs::read(machine.controller0()).expect("read"), before);
    assert!(!report.succeeded());
}

#[test]
fn unreadable_processes_refuse_the_fix_unless_forced() {
    let machine = Machine1::cemu();
    let before = fs::read(machine.controller0()).expect("read");

    let refused = machine.pads(vec![ds4_usb()], &Processes(None), &nothing(), &FIX);

    assert!(matches!(
        controller0_line(&refused).change,
        Change::Refused(_)
    ));
    assert_eq!(fs::read(machine.controller0()).expect("read"), before);
    let forced = Request { force: true, ..FIX };
    let report = machine.pads(vec![ds4_usb()], &Processes(None), &nothing(), &forced);
    assert_eq!(controller0_line(&report).change, Change::Done);
}

#[test]
fn automap_on_makes_the_run_report_only_and_the_refusal_names_the_setting() {
    let machine = Machine1::cemu();
    let before = fs::read(machine.controller0()).expect("read");
    let automap = AutoMapView::Known(BTreeMap::from([(
        "cemu".to_owned(),
        AutoMapState {
            on: true,
            setting: "`automap.cemu` in settings.json".to_owned(),
        },
    )]));

    let reported = machine.pads(vec![ds4_usb()], &idle(), &automap, &REPORT);
    assert!(
        reported.targets[0]
            .notes
            .iter()
            .any(|note| note.contains("only reports"))
    );
    assert_eq!(controller0_line(&reported).change, Change::NotAsked);

    let fixed = machine.pads(vec![ds4_usb()], &idle(), &automap, &FIX);
    let Change::Refused(why) = &controller0_line(&fixed).change else {
        panic!("{fixed:?}");
    };
    assert!(why.contains("automap.cemu"), "{why}");
    assert_eq!(fs::read(machine.controller0()).expect("read"), before);
    assert!(!fixed.succeeded());
}

#[test]
fn automap_on_for_another_emulator_does_not_stop_this_one() {
    let machine = Machine1::cemu();
    let automap = AutoMapView::Known(BTreeMap::from([(
        "dolphin".to_owned(),
        AutoMapState {
            on: true,
            setting: "`automap.dolphin`".to_owned(),
        },
    )]));

    let report = machine.pads(vec![ds4_usb()], &idle(), &automap, &FIX);

    assert_eq!(controller0_line(&report).change, Change::Done);
}

#[test]
fn a_stale_binding_is_pointed_at_a_pad_of_its_family_only_with_yes() {
    let machine = Machine1::cemu();
    let before = fs::read_to_string(machine.controller0()).expect("read");

    let without = machine.pads(vec![dualsense()], &idle(), &nothing(), &FIX);
    let line = controller0_line(&without);
    assert_eq!(line.change, Change::NeedsYes);
    assert_eq!(
        line.target.as_ref().map(|target| target.id.clone()),
        Some(format!("0_{DUALSENSE}"))
    );
    assert_eq!(
        fs::read_to_string(machine.controller0()).expect("read"),
        before
    );
    assert!(
        !without.succeeded(),
        "a stale binding that remains fails the run"
    );

    let with = machine.pads(vec![dualsense()], &idle(), &nothing(), &FIX_YES);
    assert_eq!(controller0_line(&with).change, Change::Done);
    assert_eq!(
        fs::read_to_string(machine.controller0()).expect("read"),
        before.replace(&format!("0_{DS4_BLUETOOTH}"), &format!("0_{DUALSENSE}"))
    );
    assert!(with.succeeded());
}

#[test]
fn a_stale_binding_with_no_pad_of_its_family_in_the_slot_stays_stale() {
    let machine = Machine1::cemu();
    let before = fs::read(machine.controller0()).expect("read");

    let report = machine.pads(vec![xbox()], &idle(), &nothing(), &FIX_YES);

    let line = controller0_line(&report);
    assert!(line.target.is_none(), "{line:?}");
    assert_eq!(fs::read(machine.controller0()).expect("read"), before);
    assert!(!report.succeeded());
}

#[test]
fn a_saved_profiles_stale_binding_is_only_reported_even_with_yes_and_does_not_fail_the_run() {
    let machine = Machine1::cemu();
    let profile = machine.profiles().join("Deck-P1.xml");
    fs::copy(fixtures().join("codec/emudeck/cemu/Deck-P1.xml"), &profile).expect("copy");
    let before = fs::read(&profile).expect("read");

    let report = machine.pads(vec![dualsense()], &idle(), &nothing(), &FIX_YES);

    let line = first_install(&report)
        .lines
        .iter()
        .find(|line| line.binding.file.ends_with("Deck-P1.xml"))
        .expect("the profile's binding");
    assert!(
        matches!(
            line.verdict,
            Some(emukeep_core::controllers::Verdict::Stale { .. })
        ),
        "{line:?}"
    );
    assert_ne!(line.change, Change::Done);
    assert_eq!(fs::read(&profile).expect("read"), before);
    assert!(
        report.succeeded(),
        "a saved profile's stale binding is kept for a pad not connected now: it does not fail the run; {report:?}"
    );
}

#[test]
fn files_in_a_folder_that_refuses_new_files_are_left_as_they_were() {
    use std::os::unix::fs::PermissionsExt;
    let machine = Machine1::cemu();
    let second = machine.profiles().join("controller1.xml");
    fs::copy(machine.controller0(), &second).expect("copy");
    let before0 = fs::read(machine.controller0()).expect("read");
    let before1 = fs::read(&second).expect("read");
    // Files the run cannot replace: their directory refuses a new file.
    fs::set_permissions(machine.profiles(), fs::Permissions::from_mode(0o555)).expect("chmod");

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &FIX);

    fs::set_permissions(machine.profiles(), fs::Permissions::from_mode(0o755)).expect("chmod");
    assert!(
        matches!(
            controller0_line(&report).change,
            Change::Failed(_) | Change::Refused(_)
        ),
        "{report:?}"
    );
    assert_eq!(fs::read(machine.controller0()).expect("read"), before0);
    assert_eq!(fs::read(&second).expect("read"), before1);
    assert!(!report.succeeded());
}

#[test]
fn a_saved_profiles_drifted_binding_is_fixed_like_an_active_one() {
    let machine = Machine1::cemu();
    let profile = machine.profiles().join("mine.xml");
    fs::copy(machine.controller0(), &profile).expect("copy");
    let before = fs::read_to_string(&profile).expect("read");

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &FIX);

    let line = first_install(&report)
        .lines
        .iter()
        .find(|line| line.binding.file.ends_with("mine.xml"))
        .expect("the profile's binding");
    assert_eq!(
        line.binding.slot, None,
        "a saved profile has no player slot"
    );
    assert!(
        matches!(line.verdict, Some(Verdict::Drifted { .. })),
        "{line:?}"
    );
    assert_eq!(line.change, Change::Done);
    assert_eq!(
        fs::read_to_string(&profile).expect("read"),
        before.replace(&format!("0_{DS4_BLUETOOTH}"), &format!("0_{DS4_USB}"))
    );
    assert!(report.succeeded());
}

#[test]
fn a_profile_that_cannot_be_read_does_not_undo_the_fix_of_another_file() {
    use std::os::unix::fs::PermissionsExt;
    let machine = Machine1::cemu();
    // A saved profile the run cannot read, before or after the save.
    let saved = machine.profiles().join("saved.xml");
    fs::copy(machine.controller0(), &saved).expect("copy");
    fs::set_permissions(&saved, fs::Permissions::from_mode(0o000)).expect("chmod");
    let before = fs::read_to_string(machine.controller0()).expect("read");

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &FIX);

    fs::set_permissions(&saved, fs::Permissions::from_mode(0o644)).expect("chmod");
    assert_eq!(controller0_line(&report).change, Change::Done, "{report:?}");
    assert_eq!(
        fs::read_to_string(machine.controller0()).expect("read"),
        before.replace(&format!("0_{DS4_BLUETOOTH}"), &format!("0_{DS4_USB}"))
    );
}

#[test]
fn a_save_that_fails_after_another_file_was_written_puts_that_file_back() {
    use std::os::unix::fs::PermissionsExt;
    let machine = Machine1::cemu();
    // A saved profile that links into a folder the run cannot write: the save follows the link
    // and fails there, after controller0.xml (listed first) has been written.
    let locked = machine.home.path().join("locked");
    fs::create_dir_all(&locked).expect("create");
    fs::copy(machine.controller0(), locked.join("zed.xml")).expect("copy");
    std::os::unix::fs::symlink(locked.join("zed.xml"), machine.profiles().join("zed.xml"))
        .expect("link");
    let before0 = fs::read(machine.controller0()).expect("read");
    let before_zed = fs::read(locked.join("zed.xml")).expect("read");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).expect("chmod");

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &FIX);

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("chmod");
    let Change::Failed(why) = &controller0_line(&report).change else {
        panic!("a write was made, so the change failed and was not refused: {report:?}");
    };
    assert!(!why.is_empty());
    assert_eq!(
        fs::read(machine.controller0()).expect("read"),
        before0,
        "controller0.xml was written and put back"
    );
    assert_eq!(fs::read(locked.join("zed.xml")).expect("read"), before_zed);
    assert!(
        fs::symlink_metadata(machine.profiles().join("zed.xml"))
            .expect("the link")
            .file_type()
            .is_symlink()
    );
    assert!(!report.succeeded());
}
