//! A fixture home, an intent for one emulator and a fake build of it, for the end-to-end probe
//! tests: nothing here starts a real emulator, and the user's files are the fixture's.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host};
use emukeep_core::intent::{self, Intent};
use emukeep_core::update::{self, Report};

use super::doctor::snapshot;
use super::homes::Home;
use super::probe::{Machine, Ports};

pub struct Rig {
    pub home: Home,
    pub build: PathBuf,
    pub scratch: tempfile::TempDir,
    pub intent: Intent,
    pub adapter: Box<dyn Adapter>,
    pub emulator: &'static str,
    _dir: tempfile::TempDir,
}

/// The fixture home `fixture`, the intent `toml` for `emulator`, and a build that is the folder
/// `candidate/` holding an executable named `binary`.
pub fn rig(fixture: &str, emulator: &'static str, toml: &str, binary: &str) -> Rig {
    let home = Home::from_fixture(fixture);
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir_all(dir.path().join("emulators")).expect("mkdir");
    fs::write(dir.path().join(format!("emulators/{emulator}.toml")), toml).expect("write");
    let registry = AdapterRegistry::on(Host {
        path: vec![home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(home.path())
    });
    let intent = intent::load(dir.path(), &registry).expect("the intent loads");
    let adapter = registry
        .adapter(emulator, &intent.targets()[emulator])
        .expect("an adapter");
    let build = home.path().join("candidate");
    fs::create_dir_all(&build).expect("mkdir");
    fs::write(build.join(binary), b"\x7fELF").expect("write");
    fs::set_permissions(build.join(binary), fs::Permissions::from_mode(0o755)).expect("chmod");
    Rig {
        home,
        build,
        scratch: tempfile::tempdir().expect("temp dir"),
        intent,
        adapter,
        emulator,
        _dir: dir,
    }
}

impl Rig {
    /// Probes the build with `machine`, as a candidate of release `tag`.
    pub fn probe(&self, machine: &Rc<Machine>, tag: &str) -> Report {
        let ports = Ports(machine.clone());
        let env = |_: &str| None;
        let flatpak = || Ok(());
        update::check(
            &self.intent,
            self.adapter.as_ref(),
            &update::Request {
                target: self.emulator,
                candidate: &update::Candidate {
                    path: self.build.clone(),
                    source: "a build given with --build".to_owned(),
                    tag: Some(tag.to_owned()),
                    commit: None,
                    installation: None,
                },
                timeout: Duration::from_secs(60),
                home: self.home.path(),
                env: &env,
                scratch: self.scratch.path(),
                flatpak: &flatpak,
                install_runtimes: true,
                flathub: &super::flatpak::FakeFlatpak::default(),
            },
            &update::Ports {
                launcher: &ports,
                watcher: &ports,
                clock: &ports,
                interrupted: &|| false,
            },
        )
    }

    /// Every file of the home, as it is now.
    pub fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        snapshot(self.home.path())
    }
}

/// The config at `relative` (under the user's home) in the scratch a launch was given.
pub fn scratch_file(vars: &std::collections::BTreeMap<String, String>, relative: &str) -> PathBuf {
    Path::new(&vars["HOME"]).join(relative)
}
