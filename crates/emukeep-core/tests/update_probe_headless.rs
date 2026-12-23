//! A full probe of the emulators that run with no display (RetroArch on its null drivers, Ryubing
//! with `--no-gui`), on their fixture homes with a fake build, and RetroArch's own habit of saving
//! every key it knows beside the ones it was given.

mod support;

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use emukeep_core::update::{Display, Verdict};
use support::probe::{Machine, variables};
use support::rig::{rig, scratch_file};

const RETROARCH_CFG: &str = ".config/retroarch/retroarch.cfg";
const VSYNC: &str = "[\"retroarch.cfg\"]\nvideo_vsync = \"false\"\n";

#[test]
fn ryubing_runs_with_no_display_and_no_gui_and_is_closed_by_sigterm() {
    let rig = rig(
        "ryubing-native",
        "ryubing",
        "[\"Config.json\"]\nres_scale = 3\n",
        "Ryujinx",
    );
    let given = Rc::new(RefCell::new(String::new()));
    let seen = given.clone();
    let machine = Machine::new(move |vars| {
        *seen.borrow_mut() =
            fs::read_to_string(scratch_file(vars, ".config/Ryujinx/Config.json")).expect("staged");
    });
    let before = rig.files();

    let report = rig.probe(&machine, "9.0.0");

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    let launch = machine.launches.borrow()[0].clone();
    assert_eq!(launch.display, Display::None);
    assert!(
        launch.args.iter().any(|arg| arg == "--no-gui"),
        "{:?}",
        launch.args
    );
    assert_eq!(
        variables(&launch)
            .get("SDL_VIDEO_DRIVER")
            .map(String::as_str),
        Some("dummy")
    );
    assert_eq!(*machine.closes.borrow(), ["terminate"]);
    assert!(
        given.borrow().contains("\"res_scale\": 3"),
        "{}",
        given.borrow()
    );
    assert_eq!(rig.files(), before, "the real home is byte-identical");
}

#[test]
fn retroarch_runs_with_no_display_on_null_drivers_and_is_closed_by_sigterm() {
    let rig = rig("retroarch-native", "retroarch", VSYNC, "retroarch");
    let given = Rc::new(RefCell::new(String::new()));
    let seen = given.clone();
    let machine = Machine::new(move |vars| {
        *seen.borrow_mut() = fs::read_to_string(scratch_file(vars, RETROARCH_CFG)).expect("staged");
    });
    let before = rig.files();

    let report = rig.probe(&machine, "9.0.0");

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert_eq!(machine.launches.borrow()[0].display, Display::None);
    assert_eq!(*machine.closes.borrow(), ["terminate"]);
    let given = given.borrow();
    assert!(given.contains("video_driver = \"null\"") && given.contains("audio_driver = \"null\""));
    assert!(given.contains("video_vsync = \"false\""));
    assert_eq!(rig.files(), before, "the real home is byte-identical");
}

#[test]
fn the_keys_and_file_retroarch_appends_on_saving_never_show_as_changes() {
    let rig = rig("retroarch-native", "retroarch", VSYNC, "retroarch");
    let machine = Machine::new(|vars| {
        let config = scratch_file(vars, RETROARCH_CFG);
        let mut text = fs::read_to_string(&config).expect("staged");
        // RetroArch saves every key it knows, appending those the file did not have.
        for key in [
            "zz_appended_key",
            "menu_show_load_content",
            "netplay_nickname",
        ] {
            text.push_str(&format!("{key} = \"nul\"\n"));
        }
        fs::write(&config, text).expect("write");
        // And a file of its own beside it.
        fs::write(
            config.with_file_name("retroarch-core-options.cfg"),
            "x = \"y\"\n",
        )
        .expect("write");
    });
    let before = rig.files();

    let report = rig.probe(&machine, "9.0.0");

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert_eq!(report.exit_code(), 0);
    assert!(report.entries.iter().all(|judged| judged.class.holds()));
    assert!(
        report.added.len() >= 3,
        "the appended keys are listed for information: {:?}",
        report.added
    );
    let text = report.text();
    for change in ["renamed", "dropped", "reset", "meaning"] {
        assert!(!text.contains(change), "{change} in\n{text}");
    }
    assert_eq!(rig.files(), before, "the extra file stayed in the scratch");
}

#[test]
fn an_entry_on_a_key_the_probe_seeds_is_not_judged_and_the_report_says_so() {
    // `config_save_on_exit` is what makes RetroArch save at all, so the probe sets it true; an
    // intent that sets it false would otherwise read as reset.
    let rig = rig(
        "retroarch-native",
        "retroarch",
        "[\"retroarch.cfg\"]\nvideo_vsync = \"false\"\nconfig_save_on_exit = false\n",
        "retroarch",
    );
    let given = Rc::new(RefCell::new(String::new()));
    let seen = given.clone();
    let machine = Machine::new(move |vars| {
        *seen.borrow_mut() = fs::read_to_string(scratch_file(vars, RETROARCH_CFG)).expect("staged");
    });

    let report = rig.probe(&machine, "9.0.0");

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert_eq!(report.entries.len(), 1, "only the entry that was judged");
    assert!(given.borrow().contains("config_save_on_exit = \"true\""));
    assert!(
        report
            .notes
            .iter()
            .any(|note| note.contains("config_save_on_exit")),
        "{:?}",
        report.notes
    );
}
