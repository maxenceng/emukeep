//! `pads` on fixture homes of Cemu and Dolphin, with the pads a fake listing gives.
//!
//! The homes and the controller files are the real ones the adapters' tests ship; nothing here
//! reads or writes a real user config.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host, ProcessList};
use emukeep_core::controllers::{
    ConnectedPad, EnumerateError, Library, PadEnumerator, PadType, Resolver, SdlGuid, Setup,
};
use emukeep_core::intent;

use super::model::{Change, TargetState};
use super::{AutoMapState, AutoMapView, Machine, Report, Request, run};

const DS4_BLUETOOTH: &str = "03008fe54c050000cc09000000006800";
const DS4_USB: &str = "03008fe54c050000cc09000000016800";
const DUALSENSE: &str = "030000004c050000e60c000000006800";
const XBOX: &str = "030000005e040000ea02000000006800";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../emukeep-core/tests/fixtures")
}

fn pad(
    order: usize,
    guid: &str,
    vendor: u16,
    product: u16,
    kind: PadType,
    name: &str,
) -> ConnectedPad {
    let mut bytes = [0u8; 16];
    for (byte, pair) in bytes.iter_mut().zip(guid.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).expect("ASCII"), 16).expect("hex");
    }
    ConnectedPad {
        order,
        guid: SdlGuid::from_bytes(bytes),
        vendor,
        product,
        serial: None,
        name: name.to_owned(),
        kind,
    }
}

fn ds4_usb() -> ConnectedPad {
    pad(0, DS4_USB, 0x054c, 0x09cc, PadType::Ps4, "PS4 Controller")
}

fn dualsense() -> ConnectedPad {
    pad(0, DUALSENSE, 0x054c, 0x0ce6, PadType::Ps5, "PS5 Controller")
}

fn xbox() -> ConnectedPad {
    pad(
        0,
        XBOX,
        0x045e,
        0x02ea,
        PadType::XboxOne,
        "Xbox One Controller",
    )
}

/// Lists the pads it is given through any library.
struct Listing(Vec<ConnectedPad>);

impl PadEnumerator for Listing {
    fn enumerate(&self, _: &Library, _: &Setup) -> Result<Vec<ConnectedPad>, EnumerateError> {
        Ok(self.0.clone())
    }
}

/// A process list: the names that run, or one that cannot be read.
struct Processes(Option<Vec<&'static str>>);

impl ProcessList for Processes {
    fn process_names(&self) -> io::Result<Vec<String>> {
        match &self.0 {
            Some(names) => Ok(names.iter().map(|name| (*name).to_owned()).collect()),
            None => Err(io::Error::other("no /proc")),
        }
    }

    fn flatpak_apps(&self) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn executables(&self) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
}

/// A copy of a fixture home, with Cemu's own `controller0.xml` of a DualShock 4 over Bluetooth.
struct Machine1 {
    home: tempfile::TempDir,
}

impl Machine1 {
    fn cemu() -> Self {
        let home = tempfile::tempdir().expect("temp dir");
        copy(&fixtures().join("homes/cemu-native/home"), home.path());
        let machine = Self { home };
        let profiles = machine.profiles();
        fs::create_dir_all(&profiles).expect("profiles dir");
        fs::copy(
            fixtures().join("codec/machine/cemu/controller0.xml"),
            profiles.join("controller0.xml"),
        )
        .expect("copy the real controller0.xml");
        machine
    }

    fn profiles(&self) -> PathBuf {
        self.home.path().join(".config/Cemu/controllerProfiles")
    }

    fn controller0(&self) -> PathBuf {
        self.profiles().join("controller0.xml")
    }

    /// `pads` with `listed` connected and the processes `processes` running.
    fn pads(
        &self,
        listed: Vec<ConnectedPad>,
        processes: &Processes,
        automap: &AutoMapView,
        request: &Request<'_>,
    ) -> Report {
        let host = Host {
            path: vec![self.home.path().join("usr/bin")],
            flatpak_system: None,
            ..Host::at(self.home.path())
        };
        let registry = AdapterRegistry::on(host.clone());
        let intent_dir = tempfile::tempdir().expect("temp dir");
        fs::create_dir_all(intent_dir.path().join("emulators")).expect("emulators dir");
        fs::write(intent_dir.path().join("emulators/cemu.toml"), "").expect("emulator file");
        let loaded = intent::load(intent_dir.path(), &registry).expect("the intent loads");
        let listing = Listing(listed);
        let resolver = Resolver::new(&listing, Vec::new());
        let gate = |_: &str| Ok(Vec::new());
        run(
            loaded.targets(),
            &Machine {
                registry: &registry,
                host: &host,
                resolver: &resolver,
                processes,
                automap,
                gate: &gate,
            },
            request,
        )
    }
}

fn copy(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).expect("read a fixture home") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            fs::create_dir_all(&target).expect("create a dir");
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy a file");
        }
    }
}

fn idle() -> Processes {
    Processes(Some(Vec::new()))
}

fn nothing() -> AutoMapView {
    AutoMapView::Known(BTreeMap::new())
}

const REPORT: Request<'static> = Request {
    targets: &[],
    fix: false,
    yes: false,
    force: false,
};

const FIX: Request<'static> = Request {
    fix: true,
    ..REPORT
};

const FIX_YES: Request<'static> = Request {
    fix: true,
    yes: true,
    ..REPORT
};

fn first_install(report: &Report) -> &super::model::InstallReport {
    let TargetState::Installs(installs) = &report.targets[0].state else {
        panic!("{report:?}");
    };
    &installs[0]
}

fn controller0_line(report: &Report) -> &super::model::Line {
    first_install(report)
        .lines
        .iter()
        .find(|line| line.binding.file.ends_with("controller0.xml"))
        .expect("the binding of controller0.xml")
}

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
fn a_saved_profiles_stale_binding_is_only_reported_even_with_yes_and_its_drifted_one_is_fixed() {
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
fn a_save_that_fails_leaves_every_file_of_the_target_as_it_was() {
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
