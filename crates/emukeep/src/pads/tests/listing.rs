//! What `pads` lists and reports, without writing.

use super::*;

#[test]
fn the_same_pad_on_another_connection_is_drifted_and_a_report_changes_nothing() {
    let machine = Machine1::cemu();
    let before = fs::read(machine.controller0()).expect("read");

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &REPORT);

    let line = controller0_line(&report);
    assert!(
        matches!(
            line.verdict,
            Some(emukeep_core::controllers::Verdict::Drifted { .. })
        ),
        "{line:?}"
    );
    assert_eq!(line.change, Change::NotAsked);
    assert_eq!(fs::read(machine.controller0()).expect("read"), before);
    assert!(
        report.succeeded(),
        "a drifted binding a report leaves does not fail the run"
    );
}

#[test]
fn a_target_the_intent_does_not_have_is_refused() {
    let machine = Machine1::cemu();
    let named = vec!["nothing".to_owned()];
    let request = Request {
        targets: &named,
        ..REPORT
    };

    let report = machine.pads(vec![ds4_usb()], &idle(), &nothing(), &request);

    assert!(matches!(report.targets[0].state, TargetState::Refused(_)));
    assert!(!report.succeeded());
}

#[test]
fn a_generic_target_is_listed_as_not_checked_and_does_not_fail_the_run() {
    let machine = Machine1::cemu();
    let rpcs3 =
        "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n";

    let report = machine.pads_in(
        &[("cemu", ""), ("rpcs3", rpcs3)],
        &|_| Ok(Vec::new()),
        vec![ds4_usb()],
        &idle(),
        &nothing(),
        &REPORT,
    );

    let rpcs3 = report
        .targets
        .iter()
        .find(|target| target.name == "rpcs3")
        .expect("rpcs3 is listed");
    assert!(
        matches!(rpcs3.state, TargetState::NotChecked(_)),
        "{rpcs3:?}"
    );
    assert!(super::super::text(&report).contains("rpcs3\n  not checked: "));
    assert!(report.succeeded());
}

#[test]
fn a_check_the_doctor_gate_finds_missing_stops_the_target_before_anything_is_listed() {
    let machine = Machine1::cemu();
    let before = fs::read(machine.controller0()).expect("read");

    let report = machine.pads_in(
        &[("cemu", "")],
        &|_| Err(vec!["libSDL3 does not load: no such file".to_owned()]),
        vec![ds4_usb()],
        &idle(),
        &nothing(),
        &FIX,
    );

    let TargetState::Refused(why) = &report.targets[0].state else {
        panic!("{report:?}");
    };
    assert!(why.contains("libSDL3 does not load"), "{why}");
    assert_eq!(fs::read(machine.controller0()).expect("read"), before);
    assert!(!report.succeeded());
}

#[test]
fn the_gates_warnings_are_printed_with_the_listing() {
    let machine = Machine1::cemu();

    let report = machine.pads_in(
        &[("cemu", "")],
        &|_| Ok(vec!["AutoMap state could not be read".to_owned()]),
        vec![ds4_usb()],
        &idle(),
        &nothing(),
        &REPORT,
    );

    assert!(
        super::super::text(&report).contains("  note: AutoMap state could not be read"),
        "{report:?}"
    );
    assert!(matches!(report.targets[0].state, TargetState::Installs(_)));
}

/// A report of one install whose pads were listed as `listing` says.
fn listed_with(listing: super::super::model::Listing) -> Report {
    Report {
        targets: vec![super::super::model::TargetReport {
            name: "eden".to_owned(),
            state: TargetState::Installs(vec![super::super::model::InstallReport {
                label: "Flatpak dev.eden_emu.eden".to_owned(),
                listing: Some(listing),
                not_listed: None,
                lines: Vec::new(),
                unreadable: Vec::new(),
            }]),
            notes: Vec::new(),
        }],
    }
}

fn own_sdl3() -> super::super::model::Listing {
    super::super::model::Listing {
        library: "its own libSDL3, inside its Flatpak sandbox".to_owned(),
        host_copy: false,
        own_failed: Vec::new(),
        sdl2: false,
        hints: vec![("SDL_JOYSTICK_HIDAPI".to_owned(), "1".to_owned())],
        env: Vec::new(),
        pads: vec!["PS4 Controller".to_owned()],
    }
}

#[test]
fn a_listing_with_the_emulators_own_sdl3_carries_no_warning() {
    let text = super::super::text(&listed_with(own_sdl3()));

    assert!(text.contains("pads listed with its own libSDL3, inside its Flatpak sandbox"));
    assert!(text.contains("hints: SDL_JOYSTICK_HIDAPI=1"));
    assert!(!text.contains("warning"), "{text}");
}

#[test]
fn a_listing_made_with_the_hosts_libsdl3_is_flagged_with_why_its_own_failed() {
    let listing = super::super::model::Listing {
        library: "the host's libSDL3".to_owned(),
        host_copy: true,
        own_failed: vec!["its libSDL3 needs glibc 2.38".to_owned()],
        ..own_sdl3()
    };

    let text = super::super::text(&listed_with(listing));

    assert!(
        text.contains("warning: the host's libSDL3 listed them and not the emulator's own"),
        "{text}"
    );
    assert!(text.contains("its own copy did not answer: its libSDL3 needs glibc 2.38"));
}

#[test]
fn an_emulator_that_reads_input_through_sdl2_is_flagged() {
    let listing = super::super::model::Listing {
        sdl2: true,
        ..own_sdl3()
    };

    let text = super::super::text(&listed_with(listing));

    assert!(
        text.contains("warning: the emulator reads input through SDL2"),
        "{text}"
    );
}

#[test]
fn the_old_pad_of_an_unplugged_player_is_no_failure_and_the_listing_says_unplugged() {
    let home = tempfile::tempdir().expect("temp dir");
    copy(&fixtures().join("homes/dolphin-native/home"), home.path());
    let machine = Machine1 { home };

    // The fixture's players 2 to 4 are a pad that is not connected, in ports that hold nothing.
    let report = machine.pads_in(
        &[("dolphin", "")],
        &|_| Ok(Vec::new()),
        vec![ds4_usb()],
        &idle(),
        &nothing(),
        &REPORT,
    );

    let text = super::super::text(&report);
    assert!(report.succeeded(), "{text}");
    assert!(
        text.contains("[GCPad2] Device (player 2, unplugged)"),
        "{text}"
    );
    assert!(text.contains("[GCPad1] Device (player 1)"), "{text}");
}
