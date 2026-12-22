//! `pads` on fixture homes of Cemu and Dolphin, with the pads a fake listing gives.
//!
//! The homes and the controller files are the real ones the adapters' tests ship; nothing here
//! reads or writes a real user config.

mod fix;
mod listing;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host, ProcessList};
use emukeep_core::controllers::{
    ConnectedPad, EnumerateError, Library, PadEnumerator, PadType, Resolver, SdlGuid, Setup,
};
use emukeep_core::intent;

pub(super) use super::model::{Change, TargetState};
pub(super) use super::{AutoMapState, AutoMapView, Gate, Machine, Report, Request, run};
pub(super) use emukeep_core::controllers::Verdict;

pub(super) const DS4_BLUETOOTH: &str = "03008fe54c050000cc09000000006800";
pub(super) const DS4_USB: &str = "03008fe54c050000cc09000000016800";
pub(super) const DUALSENSE: &str = "030000004c050000e60c000000006800";
pub(super) const XBOX: &str = "030000005e040000ea02000000006800";

pub(super) fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../emukeep-core/tests/fixtures")
}

pub(super) fn pad(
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
        details: Default::default(),
    }
}

pub(super) fn ds4_usb() -> ConnectedPad {
    pad(0, DS4_USB, 0x054c, 0x09cc, PadType::Ps4, "PS4 Controller")
}

pub(super) fn dualsense() -> ConnectedPad {
    pad(0, DUALSENSE, 0x054c, 0x0ce6, PadType::Ps5, "PS5 Controller")
}

pub(super) fn xbox() -> ConnectedPad {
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
pub(super) struct Listing(pub(super) Vec<ConnectedPad>);

impl PadEnumerator for Listing {
    fn enumerate(&self, _: &Library, _: &Setup) -> Result<Vec<ConnectedPad>, EnumerateError> {
        Ok(self.0.clone())
    }
}

/// A process list: the names that run, or one that cannot be read.
pub(super) struct Processes(pub(super) Option<Vec<&'static str>>);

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
pub(super) struct Machine1 {
    pub(super) home: tempfile::TempDir,
}

impl Machine1 {
    pub(super) fn cemu() -> Self {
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

    pub(super) fn profiles(&self) -> PathBuf {
        self.home.path().join(".config/Cemu/controllerProfiles")
    }

    pub(super) fn controller0(&self) -> PathBuf {
        self.profiles().join("controller0.xml")
    }

    /// `pads` with `listed` connected and the processes `processes` running, for an intent of
    /// Cemu alone whose checks all pass.
    pub(super) fn pads(
        &self,
        listed: Vec<ConnectedPad>,
        processes: &Processes,
        automap: &AutoMapView,
        request: &Request<'_>,
    ) -> Report {
        self.pads_in(
            &[("cemu", "")],
            &|_| Ok(Vec::new()),
            listed,
            processes,
            automap,
            request,
        )
    }

    /// `pads` for an intent of the emulator files `emulators` (name and text), with the doctor's
    /// checks of each target as `gate` says.
    pub(super) fn pads_in(
        &self,
        emulators: &[(&str, &str)],
        gate: &dyn Fn(&str) -> Gate,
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
        for (name, text) in emulators {
            fs::write(
                intent_dir.path().join(format!("emulators/{name}.toml")),
                text,
            )
            .expect("emulator file");
        }
        let loaded = intent::load(intent_dir.path(), &registry).expect("the intent loads");
        let listing = Listing(listed);
        let resolver = Resolver::new(&listing, Vec::new());
        run(
            loaded.targets(),
            &Machine {
                registry: &registry,
                host: &host,
                resolver: &resolver,
                processes,
                automap,
                gate,
            },
            request,
        )
    }
}

pub(super) fn copy(from: &Path, to: &Path) {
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

pub(super) fn idle() -> Processes {
    Processes(Some(Vec::new()))
}

pub(super) fn nothing() -> AutoMapView {
    AutoMapView::Known(BTreeMap::new())
}

pub(super) const REPORT: Request<'static> = Request {
    targets: &[],
    fix: false,
    yes: false,
    force: false,
};

pub(super) const FIX: Request<'static> = Request {
    fix: true,
    ..REPORT
};

pub(super) const FIX_YES: Request<'static> = Request {
    fix: true,
    yes: true,
    ..REPORT
};

pub(super) fn first_install(report: &Report) -> &super::model::InstallReport {
    let TargetState::Installs(installs) = &report.targets[0].state else {
        panic!("{report:?}");
    };
    &installs[0]
}

pub(super) fn controller0_line(report: &Report) -> &super::model::Line {
    first_install(report)
        .lines
        .iter()
        .find(|line| line.binding.file.ends_with("controller0.xml"))
        .expect("the binding of controller0.xml")
}
