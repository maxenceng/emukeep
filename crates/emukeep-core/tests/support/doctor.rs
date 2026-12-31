//! A machine for `doctor` to examine: a fixture home with an intent dir in it, a fake process
//! list and the adapter registry. Nothing here reads a real user config.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::version::{self, ShippedTable};
use emukeep_core::adapters::{
    Adapter, AdapterError, AdapterRegistry, IdRules, Install, InstallKind, Installation, OpenFile,
    ProbeRecipe, ProcessList, RunState, Unsupported,
};
use emukeep_core::apply::Adapters;
use emukeep_core::display::{Detection, Output, Reading};
use emukeep_core::doctor::{
    self, AdapterSource, AutoMapFinding, Machine, Report, RuntimeNeed, SdlFinding, UpdateTools,
};
use emukeep_core::intent::{
    AdapterKind, Device, GpuClass, NativeKey, SemanticEntry, Target, TargetCatalog,
};
use emukeep_core::update::{Budget, PolkitAnswer};

use super::contract::FakeProcesses;
use super::homes::Home;

/// A fixture home and the intent dir under it, at `~/.config/emukeep`.
pub struct Fixture {
    pub home: Home,
    pub processes: Box<dyn ProcessList>,
}

impl Fixture {
    /// The `rpcs3` fixture home, with no intent dir yet.
    pub fn new() -> Self {
        Self {
            home: Home::from_fixture("rpcs3"),
            processes: Box::new(FakeProcesses::default()),
        }
    }

    pub fn intent_dir(&self) -> PathBuf {
        self.home.path().join(".config/emukeep")
    }

    /// Writes `text` to `relative` in the intent dir, creating the dir.
    pub fn intent_file(&self, relative: &str, text: &str) -> &Self {
        let path = self.intent_dir().join(relative);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create the intent dir");
        fs::write(path, text).expect("write an intent file");
        self
    }

    /// `doctor` on this machine, with the adapter registry.
    pub fn examine(&self) -> Report {
        self.examine_with(&AdapterRegistry::new(self.home.path()))
    }

    /// `doctor` on this machine, with `adapters` in place of the registry.
    pub fn examine_with(&self, adapters: &dyn AdapterSource) -> Report {
        self.examine_finding(adapters, AutoMapFinding::NotInstalled)
    }

    /// `doctor` on this machine, told `automap` of EmuDeck by the command that runs it.
    pub fn examine_automap(&self, automap: AutoMapFinding) -> Report {
        self.examine_finding(&AdapterRegistry::new(self.home.path()), automap)
    }

    /// `doctor` on this machine, told by `sdl` what loading each target's SDL3 found.
    pub fn examine_sdl(
        &self,
        adapters: &dyn AdapterSource,
        sdl: &dyn Fn(&str, &dyn Adapter) -> SdlFinding,
    ) -> Report {
        self.examine_all(adapters, AutoMapFinding::NotInstalled, sdl)
    }

    /// `doctor` on this machine, told by `display` what its display matched in the intent.
    pub fn examine_display(
        &self,
        display: &dyn Fn(
            &emukeep_core::intent::Intent,
        ) -> Result<Option<emukeep_core::display::Matched>, String>,
    ) -> Report {
        let home = self.home.path().to_owned();
        let env = move |name: &str| (name == "HOME").then(|| OsString::from(&home));
        let registry = AdapterRegistry::new(self.home.path());
        doctor::examine(&Machine {
            intent_flag: None,
            env: &env,
            adapters: &registry,
            processes: self.processes.as_ref(),
            automap: AutoMapFinding::NotInstalled,
            sdl: &|_, _| SdlFinding::NotChecked,
            display,
            update: &Tools::default(),
            import: &ImportKit::default(),
        })
    }

    fn examine_finding(&self, adapters: &dyn AdapterSource, automap: AutoMapFinding) -> Report {
        self.examine_all(adapters, automap, &|_, _| SdlFinding::NotChecked)
    }

    fn examine_all(
        &self,
        adapters: &dyn AdapterSource,
        automap: AutoMapFinding,
        sdl: &dyn Fn(&str, &dyn Adapter) -> SdlFinding,
    ) -> Report {
        let home = self.home.path().to_owned();
        let env = move |name: &str| (name == "HOME").then(|| OsString::from(&home));
        doctor::examine(&Machine {
            intent_flag: None,
            env: &env,
            adapters,
            processes: self.processes.as_ref(),
            automap,
            sdl,
            display: &|intent| {
                emukeep_core::display::match_profile(intent.profiles(), &known(), None)
            },
            update: &Tools::default(),
            import: &ImportKit::default(),
        })
    }

    /// `doctor` on this machine, told by `tools` what the machine has for a probe.
    pub fn examine_update(&self, adapters: &dyn AdapterSource, tools: &Tools) -> Report {
        let home = self.home.path().to_owned();
        let env = move |name: &str| (name == "HOME").then(|| OsString::from(&home));
        doctor::examine(&Machine {
            intent_flag: None,
            env: &env,
            adapters,
            processes: self.processes.as_ref(),
            automap: AutoMapFinding::NotInstalled,
            sdl: &|_, _| SdlFinding::NotChecked,
            display: &|_| Ok(None),
            update: tools,
            import: &ImportKit::default(),
        })
    }

    /// `doctor` on this machine, told by `kit` what import has on it.
    pub fn examine_import(&self, kit: &ImportKit) -> Report {
        self.examine_import_on(&AdapterRegistry::new(self.home.path()), kit)
    }

    /// The same, reading the adapters of `registry`.
    pub fn examine_import_on(&self, registry: &AdapterRegistry, kit: &ImportKit) -> Report {
        let home = self.home.path().to_owned();
        let env = move |name: &str| (name == "HOME").then(|| OsString::from(&home));
        doctor::examine(&Machine {
            intent_flag: None,
            env: &env,
            adapters: registry,
            processes: self.processes.as_ref(),
            automap: AutoMapFinding::NotInstalled,
            sdl: &|_, _| SdlFinding::NotChecked,
            display: &|_| Ok(None),
            update: &Tools::default(),
            import: kit,
        })
    }
}

/// What a machine has for `import`: every tool, and an importer for the systems named.
pub struct ImportKit {
    pub systems: Vec<String>,
    pub seven_zip: Result<(), String>,
    pub notify_send: Result<(), String>,
    pub nsz: Result<std::path::PathBuf, String>,
    pub ps3dec: Result<std::path::PathBuf, String>,
    pub ps4_pkg_tool: Result<std::path::PathBuf, String>,
}

impl Default for ImportKit {
    fn default() -> Self {
        Self::importing(&[])
    }
}

impl ImportKit {
    pub fn importing(systems: &[&str]) -> Self {
        Self {
            systems: systems.iter().map(|s| (*s).to_owned()).collect(),
            seven_zip: Ok(()),
            notify_send: Ok(()),
            nsz: Ok(std::path::PathBuf::from("/usr/bin/nsz")),
            ps3dec: Ok(std::path::PathBuf::from("/usr/bin/PS3Dec")),
            ps4_pkg_tool: Ok(std::path::PathBuf::from("/usr/bin/ps4-pkg-tool")),
        }
    }
}

impl emukeep_core::doctor::ImportTools for ImportKit {
    fn importers(&self) -> Vec<String> {
        self.systems.clone()
    }

    fn seven_zip(&self) -> Result<(), String> {
        self.seven_zip.clone()
    }

    fn notify_send(&self) -> Result<(), String> {
        self.notify_send.clone()
    }

    fn nsz(&self, _: Option<&std::path::Path>) -> Result<std::path::PathBuf, String> {
        self.nsz.clone()
    }

    fn ps3dec(&self) -> Result<std::path::PathBuf, String> {
        self.ps3dec.clone()
    }

    /// The program the intent names, as the command finds it; else the machine's own.
    fn ps4_pkg_tool(
        &self,
        configured: Option<&std::path::Path>,
    ) -> Result<std::path::PathBuf, String> {
        match configured {
            Some(path) => Ok(path.to_owned()),
            None => self.ps4_pkg_tool.clone(),
        }
    }

    /// Runs the fixture home's fake RPCS3, never a real one: the doctor tests put it there.
    fn rpcs3_version(
        &self,
        install: &emukeep_core::adapters::Rpcs3Install,
    ) -> Result<emukeep_core::adapters::version::Version, String> {
        emukeep_core::import::ps3::read_version(install)
    }
}

/// What a machine has of the tools a probe needs: all of them, unless a test takes one away.
pub struct Tools {
    pub gamescope: Result<(), String>,
    pub flatpak: Result<Vec<u64>, String>,
    pub github: Result<Budget, String>,
    pub space: Result<u64, String>,
    pub ostree: Result<(), String>,
    /// The runtime the tip of a Flatpak needs that is not installed, with its download size.
    pub runtime: Result<Option<RuntimeNeed>, String>,
    /// The bytes free in a Flatpak installation.
    pub installation_space: Result<u64, String>,
    /// What polkit says of a system Flatpak update from this process.
    pub polkit: Result<PolkitAnswer, String>,
    pub notify_send: Result<(), String>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            gamescope: Ok(()),
            flatpak: Ok(vec![1, 16, 0]),
            github: Ok(Budget {
                remaining: 55,
                limit: 60,
                resets: "2026-12-23 14:00:00 UTC".to_owned(),
            }),
            space: Ok(50_000_000_000),
            ostree: Ok(()),
            runtime: Ok(None),
            installation_space: Ok(50_000_000_000),
            polkit: Ok(PolkitAnswer::Authorised),
            notify_send: Ok(()),
        }
    }
}

impl UpdateTools for Tools {
    fn gamescope(&self) -> Result<(), String> {
        self.gamescope.clone()
    }

    fn flatpak(&self) -> Result<Vec<u64>, String> {
        self.flatpak.clone()
    }

    fn github(&self) -> Result<Budget, String> {
        self.github.clone()
    }

    fn free_space(&self) -> Result<u64, String> {
        self.space.clone()
    }

    fn ostree(&self) -> Result<(), String> {
        self.ostree.clone()
    }

    fn tip_runtime(&self, _: Installation, _: &str) -> Result<Option<RuntimeNeed>, String> {
        self.runtime.clone()
    }

    fn free_space_at(&self, _: &Path) -> Result<u64, String> {
        self.installation_space.clone()
    }

    fn polkit(&self) -> Result<PolkitAnswer, String> {
        self.polkit.clone()
    }

    fn notify_send(&self) -> Result<(), String> {
        self.notify_send.clone()
    }
}

/// A display that is fully known, so that no check of it warns: a desktop with a 1080p output.
fn known() -> Detection {
    Detection {
        device: Reading::Known(Device::Desktop),
        output: Reading::Known(Output {
            width: 1920,
            height: 1080,
            source: "a fixture".to_owned(),
        }),
        gpu: Reading::Known(GpuClass::Discrete),
    }
}

/// A system that will not list its processes.
pub struct Unlistable;

impl ProcessList for Unlistable {
    fn process_names(&self) -> std::io::Result<Vec<String>> {
        Err(std::io::Error::other("permission denied"))
    }

    fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
        Err(std::io::Error::other("permission denied"))
    }
}

/// Every file under `dir` with its bytes, to tell whether anything changed.
pub fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    super::files_under(dir)
        .into_iter()
        .map(|path| {
            let bytes = fs::read(&path).expect("read a home file");
            (path, bytes)
        })
        .collect()
}

/// Knows `eden` as an emulator with the shipped Eden tables and the given installs, each with a
/// `qt-config.ini` in the home; every other target goes to the registry, as generic.
pub struct WithEden {
    pub registry: AdapterRegistry,
    pub installs: Vec<Install>,
}

impl WithEden {
    pub fn new(home: &Path, mut installs: Vec<Install>) -> Self {
        let config = home.join(".config/eden/qt-config.ini");
        fs::create_dir_all(config.parent().expect("a parent")).expect("create the Eden dir");
        fs::write(&config, "[Renderer]\n").expect("write the Eden config");
        for install in &mut installs {
            install
                .files
                .insert("qt-config.ini".to_owned(), config.clone());
        }
        Self {
            registry: AdapterRegistry::new(home),
            installs,
        }
    }
}

impl TargetCatalog for WithEden {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        (target == "eden").then_some(AdapterKind::Emulator)
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }
}

impl AdapterSource for WithEden {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        if name == "eden" {
            Some(Box::new(FakeEden {
                installs: self.installs.clone(),
            }))
        } else {
            self.registry.adapter(name, target)
        }
    }
}

impl Adapters for WithEden {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        AdapterSource::adapter(self, name, target)
    }
}

/// An Eden install of `kind` at `version`.
pub fn eden_install(kind: InstallKind, version: &str) -> Install {
    Install {
        kind,
        version: Some(
            version::eden()
                .expect("the shipped tables")
                .version(version)
                .expect("an Eden version"),
        ),
        files: BTreeMap::new(),
        start: None,
    }
}

/// Eden as far as `doctor` asks: its tables, its installs, and a process called `eden`.
struct FakeEden {
    installs: Vec<Install>,
}

impl Adapter for FakeEden {
    fn target(&self) -> &str {
        "eden"
    }

    fn shipped_table(&self) -> Option<&'static ShippedTable> {
        Some(&version::EDEN)
    }

    fn flatpak_app(&self) -> Option<&'static str> {
        Some("dev.eden_emu.eden")
    }

    fn installs(&self) -> Vec<Install> {
        self.installs.clone()
    }

    fn open(&self, _: &Install, _: &str) -> Result<OpenFile, AdapterError> {
        Err(Unsupported {
            what: "opening files",
        }
        .into())
    }

    fn game_file(&self, _: &Install, _: &str, _: &str) -> Result<PathBuf, Unsupported> {
        Err(Unsupported {
            what: "per-game files",
        })
    }

    fn is_running(&self, processes: &dyn ProcessList) -> RunState {
        match processes.process_names() {
            Ok(names) if names.iter().any(|n| n == "eden") => RunState::Running,
            Ok(_) => RunState::NotRunning,
            Err(_) => RunState::CannotList,
        }
    }

    fn probe_recipe(&self, _: &Install) -> Result<ProbeRecipe, Unsupported> {
        Err(Unsupported { what: "probing" })
    }

    fn id_rules(&self, _: &Install) -> Result<IdRules, AdapterError> {
        Err(Unsupported { what: "id rules" }.into())
    }

    fn content_destination(&self, _: &Path, _: &Path) -> Result<PathBuf, AdapterError> {
        Err(Unsupported { what: "content" }.into())
    }
}
