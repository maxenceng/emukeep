//! `import --install-watch`: the systemd user units that start an import when a watch folder
//! changes, and every 15 minutes as a fallback. `systemctl` is a fake and the units folder is a
//! fixture: nothing here reaches a real systemd.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::import::install_watch;
use emukeep_core::systemd::{Answer, MARKER};

struct Systemctl {
    ran: RefCell<Vec<String>>,
    /// The units this systemd has enabled.
    enabled: Vec<&'static str>,
}

impl Systemctl {
    fn new(enabled: &[&'static str]) -> Self {
        Self {
            ran: RefCell::default(),
            enabled: enabled.to_vec(),
        }
    }

    fn run(&self, args: &[&str]) -> Result<Answer, String> {
        self.ran.borrow_mut().push(args.join(" "));
        let success = match args {
            ["--user", "is-enabled", unit] => self.enabled.contains(unit),
            _ => true,
        };
        Ok(Answer {
            success,
            text: String::new(),
        })
    }
}

fn folders(root: &Path) -> Vec<PathBuf> {
    vec![root.join("Downloads/switch"), root.join("My Games/ps3")]
}

#[test]
fn the_units_watch_each_folder_run_the_import_and_back_it_with_a_timer() {
    let root = tempfile::tempdir().expect("root");
    let units = root.path().join("units");
    let systemctl = Systemctl::new(&[]);

    let said = install_watch(
        &units,
        Path::new("/opt/emukeep/emukeep"),
        &folders(root.path()),
        &|args| systemctl.run(args),
    )
    .expect("installed");

    let read = |name: &str| fs::read_to_string(units.join(name)).expect(name);
    let path = read("emukeep-import.path");
    assert!(path.starts_with(MARKER), "{path}");
    for folder in folders(root.path()) {
        assert!(
            path.contains(&format!("PathChanged={}\n", folder.display())),
            "{path}"
        );
    }
    assert!(path.contains("Unit=emukeep-import.service"), "{path}");
    assert!(path.contains("WantedBy=default.target"), "{path}");
    let service = read("emukeep-import.service");
    assert!(service.contains("Type=oneshot"), "{service}");
    assert!(
        service.contains("ExecStart=\"/opt/emukeep/emukeep\" import\n"),
        "{service}"
    );
    let timer = read("emukeep-import.timer");
    assert!(timer.contains("OnBootSec=2min"), "{timer}");
    assert!(timer.contains("OnUnitInactiveSec=15min"), "{timer}");
    assert!(timer.contains("Unit=emukeep-import.service"), "{timer}");
    assert!(timer.contains("WantedBy=timers.target"), "{timer}");
    for folder in folders(root.path()) {
        assert!(folder.is_dir(), "{} is made", folder.display());
    }
    assert_eq!(
        *systemctl.ran.borrow(),
        [
            "--user is-enabled emu-import.path",
            "--user is-enabled emu-import.timer",
            "--user daemon-reload",
            "--user enable --now emukeep-import.path",
            "--user enable --now emukeep-import.timer",
        ]
    );
    assert!(said.contains("emukeep-import.path"), "{said}");
}

#[test]
fn while_emuscripts_units_are_enabled_it_refuses_naming_them_and_how_to_turn_them_off() {
    let root = tempfile::tempdir().expect("root");
    let units = root.path().join("units");
    let systemctl = Systemctl::new(&["emu-import.path", "emu-import.timer"]);

    let why = install_watch(
        &units,
        Path::new("/usr/bin/emukeep"),
        &folders(root.path()),
        &|args| systemctl.run(args),
    )
    .expect_err("refused");

    assert!(why.contains("emu-import.path"), "{why}");
    assert!(why.contains("emu-import.timer"), "{why}");
    assert!(
        why.contains("systemctl --user disable --now emu-import.path emu-import.timer"),
        "{why}"
    );
    assert!(!units.exists(), "nothing was written");
    assert!(!folders(root.path())[0].exists(), "no folder was made");
    assert!(
        !systemctl
            .ran
            .borrow()
            .iter()
            .any(|call| call.contains("enable --now")),
        "{:?}",
        systemctl.ran
    );
}

#[test]
fn one_of_the_two_enabled_is_enough_to_refuse_and_only_it_is_named() {
    let root = tempfile::tempdir().expect("root");
    let systemctl = Systemctl::new(&["emu-import.timer"]);

    let why = install_watch(
        &root.path().join("units"),
        Path::new("/usr/bin/emukeep"),
        &folders(root.path()),
        &|args| systemctl.run(args),
    )
    .expect_err("refused");

    assert!(why.contains("emu-import.timer is enabled"), "{why}");
    assert!(!why.contains("emu-import.path is enabled"), "{why}");
}

#[test]
fn a_unit_emukeep_did_not_write_is_never_touched() {
    let root = tempfile::tempdir().expect("root");
    let units = root.path().join("units");
    fs::create_dir_all(&units).expect("units");
    fs::write(
        units.join("emukeep-import.timer"),
        "[Timer]\nOnCalendar=hourly\n",
    )
    .expect("theirs");
    let systemctl = Systemctl::new(&[]);

    let why = install_watch(
        &units,
        Path::new("/usr/bin/emukeep"),
        &folders(root.path()),
        &|args| systemctl.run(args),
    )
    .expect_err("refused");

    assert!(
        why.contains("emukeep-import.timer was not written by emukeep"),
        "{why}"
    );
    assert_eq!(
        fs::read_to_string(units.join("emukeep-import.timer")).expect("kept"),
        "[Timer]\nOnCalendar=hourly\n"
    );
    assert!(
        !systemctl
            .ran
            .borrow()
            .iter()
            .any(|call| call.contains("enable --now")),
        "nothing is enabled after a refusal"
    );
}

#[test]
fn installing_again_replaces_its_own_units() {
    let root = tempfile::tempdir().expect("root");
    let units = root.path().join("units");
    let systemctl = Systemctl::new(&[]);
    for _ in 0..2 {
        install_watch(
            &units,
            Path::new("/usr/bin/emukeep"),
            &folders(root.path()),
            &|args| systemctl.run(args),
        )
        .expect("installed");
    }
    assert!(units.join("emukeep-import.path").is_file());
}

#[test]
fn a_folder_a_unit_file_cannot_hold_is_refused_before_anything_is_written() {
    let root = tempfile::tempdir().expect("root");
    let units = root.path().join("units");
    let systemctl = Systemctl::new(&[]);

    let why = install_watch(
        &units,
        Path::new("/usr/bin/emukeep"),
        &[root.path().join("100% games\nx")],
        &|args| systemctl.run(args),
    )
    .expect_err("refused");

    assert!(why.contains("cannot be written into a unit file"), "{why}");
    assert!(!units.exists());
}
