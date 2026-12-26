//! `prune --apply` refuses a target whose emulator runs and still prunes, and backs up, the others.

mod support;

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use emukeep_core::apply::Status;
use support::apply::{machine, registry};
use support::contract::FakeProcesses;
use support::prune::{Kept, run, write};

const DOLPHIN: &str = ".local/share/dolphin-emu/GameSettings/GM4E01.ini";
const PCSX2: &str = ".config/PCSX2/gamesettings/SLUS-21269_28703748.ini";

fn copy_missing(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for entry in fs::read_dir(from).expect("read") {
        let entry = entry.expect("entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("type").is_dir() {
            copy_missing(&entry.path(), &target);
        } else if !target.exists() {
            fs::copy(entry.path(), &target).expect("copy");
        }
    }
}

#[test]
fn a_running_target_is_refused_untouched_while_another_is_pruned_and_backed_up() {
    let mut fixture = machine("pcsx2-native", "pcsx2", "");
    fixture.intent_file("emulators/dolphin.toml", "");
    let dolphin_home =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/homes/dolphin-native/home");
    copy_missing(&dolphin_home, fixture.home.path());
    fixture.processes = Box::new(FakeProcesses {
        names: vec!["dolphin-emu"],
        flatpak: vec![],
    });
    write(&fixture, DOLPHIN, "[Core]\nCPUThread = True\n");
    write(
        &fixture,
        PCSX2,
        "[EmuCore/GS]\nupscale_multiplier = 4\nOther = 1\n",
    );
    // The running target's file is old, so a write would show in its mtime.
    let old = SystemTime::now() - Duration::from_secs(86_400);
    let dolphin = fixture.home.path().join(DOLPHIN);
    fs::File::options()
        .write(true)
        .open(&dolphin)
        .expect("open")
        .set_modified(old)
        .expect("mtime");
    let before = (
        fs::read(&dolphin).expect("bytes"),
        fs::metadata(&dolphin)
            .expect("meta")
            .modified()
            .expect("mtime"),
    );
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    let report = run(&fixture, &registry(&fixture), &[], true, &backups);

    let status = |name: &str| {
        report
            .targets
            .iter()
            .find(|t| t.target == name)
            .unwrap_or_else(|| panic!("{name} missing from {report:?}"))
    };
    assert_eq!(status("dolphin").status, Status::Refused, "{report:?}");
    assert_eq!(status("pcsx2").status, Status::Written, "{report:?}");
    assert_eq!(fixture.home.read(PCSX2), "[EmuCore/GS]\nOther = 1\n");
    let kept = backups.asked.borrow();
    assert_eq!(kept.len(), 1, "only the pruned target is backed up");
    assert_eq!(kept[0].0, "pcsx2");
    assert!(backups.copy_of(&fixture.home.path().join(PCSX2)).is_file());
    let after = (
        fs::read(&dolphin).expect("bytes"),
        fs::metadata(&dolphin)
            .expect("meta")
            .modified()
            .expect("mtime"),
    );
    assert_eq!(after, before);
    assert!(!report.succeeded());
}
