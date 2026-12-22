//! The adapter registry: which targets have a named adapter, and the adapter of each target.

use std::path::Path;
use std::sync::Arc;

use super::adapter::Adapter;
use super::appimage::{AppImageRuntime, RunsImage};
use super::azahar::{self, AzaharAdapter};
use super::cemu::{self, CemuAdapter};
use super::dolphin::{self, DolphinAdapter};
use super::duckstation::{self, DuckstationAdapter};
use super::eden::{self, EdenAdapter};
use super::emudeck::EmuDeckAdapter;
use super::esde::EsDeAdapter;
use super::generic::GenericFileAdapter;
use super::host::Host;
use super::pcsx2::{self, Pcsx2Adapter};
use super::retroarch::{self, RetroArchAdapter};
use super::ryubing::{self, RyubingAdapter};
use crate::intent::{AdapterKind, NativeKey, SemanticEntry, Target, TargetCatalog, TargetKind};

/// Every adapter there is: the named ones, and the generic file adapter for any other target.
#[derive(Debug, Clone)]
pub struct AdapterRegistry {
    host: Host,
    appimages: Arc<dyn AppImageRuntime>,
}

impl AdapterRegistry {
    /// A registry for the user whose home dir is `home`: where `~` points in a generic target's
    /// paths.
    pub fn new(home: &Path) -> Self {
        Self::on(Host::at(home))
    }

    /// A registry for `host`: its home, variables and installs.
    pub fn on(host: Host) -> Self {
        Self {
            host,
            appimages: Arc::new(RunsImage),
        }
    }

    /// The same registry, reading AppImages with `runtime` in place of their own.
    #[must_use]
    pub fn with_appimage_runtime(self, runtime: Arc<dyn AppImageRuntime>) -> Self {
        Self {
            appimages: runtime,
            ..self
        }
    }

    /// The adapter of `target`, called `name` in the intent.
    pub fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        match (target.kind, named(name)) {
            (TargetKind::Emulator, Some(Named::Dolphin)) => {
                Some(Box::new(DolphinAdapter::new(name, self.host.clone())))
            }
            (TargetKind::Emulator, Some(Named::Pcsx2)) => Some(Box::new(
                Pcsx2Adapter::with_runtime(name, self.host.clone(), self.appimages.clone()),
            )),
            (TargetKind::Emulator, Some(Named::Duckstation)) => Some(Box::new(
                DuckstationAdapter::with_runtime(name, self.host.clone(), self.appimages.clone()),
            )),
            (TargetKind::Emulator, Some(Named::Eden)) => Some(Box::new(EdenAdapter::with_runtime(
                name,
                self.host.clone(),
                self.appimages.clone(),
            ))),
            (TargetKind::Emulator, Some(Named::Cemu)) => Some(Box::new(CemuAdapter::with_runtime(
                name,
                self.host.clone(),
                self.appimages.clone(),
            ))),
            (TargetKind::Emulator, Some(Named::Azahar)) => Some(Box::new(
                AzaharAdapter::with_runtime(name, self.host.clone(), self.appimages.clone()),
            )),
            (TargetKind::Emulator, Some(Named::RetroArch)) => Some(Box::new(
                RetroArchAdapter::with_runtime(name, self.host.clone(), self.appimages.clone()),
            )),
            (TargetKind::Emulator, Some(Named::Ryubing)) => Some(Box::new(
                RyubingAdapter::with_runtime(name, self.host.clone(), self.appimages.clone()),
            )),
            (TargetKind::Frontend, Some(Named::EmuDeck)) => {
                Some(Box::new(EmuDeckAdapter::new(name, self.host.clone())))
            }
            (TargetKind::Frontend, Some(Named::EsDe)) => {
                Some(Box::new(EsDeAdapter::new(name, self.host.clone())))
            }
            (TargetKind::Generic, _) => Some(Box::new(GenericFileAdapter::new(
                name,
                target,
                &self.host.home,
            ))),
            (TargetKind::Emulator | TargetKind::Frontend, _) => None,
        }
    }

    /// The EmuDeck adapter of this machine, whether or not the intent names it: `doctor` reports
    /// its AutoMap state with or without an entry for it.
    pub fn emudeck(&self) -> EmuDeckAdapter {
        EmuDeckAdapter::new("emudeck", self.host.clone())
    }
}

impl TargetCatalog for AdapterRegistry {
    fn kind(&self, target: &str) -> Option<AdapterKind> {
        named(target).map(|named| match named {
            Named::Dolphin
            | Named::Pcsx2
            | Named::Duckstation
            | Named::Eden
            | Named::Cemu
            | Named::Azahar
            | Named::RetroArch
            | Named::Ryubing => AdapterKind::Emulator,
            Named::EmuDeck | Named::EsDe => AdapterKind::Frontend,
        })
    }

    /// ES-DE takes content files only.
    fn takes_native_entries(&self, target: &str) -> bool {
        !matches!(named(target), Some(Named::EsDe))
    }

    /// EmuDeck copies some `settings.json` keys into `settings.sh`.
    fn twin(&self, target: &str, key: &NativeKey) -> Option<NativeKey> {
        match named(target)? {
            Named::EmuDeck => super::version::emudeck().twin(key).cloned(),
            _ => None,
        }
    }

    fn semantic_keys(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<NativeKey> {
        match named(target) {
            Some(Named::Dolphin) => dolphin::owned_keys(entry),
            Some(Named::Pcsx2) => pcsx2::owned_keys(entry),
            Some(Named::Duckstation) => duckstation::owned_keys(entry),
            Some(Named::Eden) => eden::owned_keys(entry),
            Some(Named::Cemu) => cemu::owned_keys(entry),
            Some(Named::Azahar) => azahar::owned_keys(entry),
            Some(Named::RetroArch) => retroarch::owned_keys(entry),
            Some(Named::Ryubing) => ryubing::owned_keys(entry),
            Some(Named::EmuDeck | Named::EsDe) | None => Vec::new(),
        }
    }

    fn game_id_problem(&self, target: &str, id: &str) -> Option<String> {
        match named(target)? {
            Named::Dolphin => dolphin::check_game_id(id).err(),
            Named::Pcsx2 => pcsx2::check_game_id(id).err(),
            Named::Duckstation => duckstation::check_game_id(id).err(),
            Named::Eden => eden::check_game_id(id).err(),
            Named::Cemu => cemu::check_game_id(id).err(),
            Named::Azahar => azahar::check_game_id(id).err(),
            Named::RetroArch => retroarch::check_game_id(id).err(),
            Named::Ryubing => ryubing::check_game_id(id).err(),
            Named::EmuDeck | Named::EsDe => None,
        }
    }

    fn layout_game_id_problem(&self, system: &str, id: &str) -> Option<String> {
        let targets: &[&str] = match system {
            "gamecube" | "wii" => &["dolphin"],
            "wiiu" => &["cemu"],
            "switch" => &["eden", "ryubing"],
            "3ds" => &["azahar"],
            "ps1" => &["duckstation"],
            "ps2" => &["pcsx2"],
            "retropad" => &["retroarch"],
            _ => return None,
        };
        let mut problems = Vec::new();
        for target in targets {
            match self.game_id_problem(target, id) {
                None => return None,
                Some(problem) => problems.push(problem),
            }
        }
        problems.into_iter().next()
    }

    fn game_key_problem(&self, target: &str, key: &NativeKey) -> Option<String> {
        match named(target)? {
            Named::Eden => eden::game_key_problem(key),
            Named::Azahar => azahar::game_key_problem(key),
            Named::Ryubing => ryubing::game_key_problem(key),
            _ => None,
        }
    }

    fn enabling_owns(&self, target: &str, key: &NativeKey) -> bool {
        match named(target) {
            Some(Named::Eden) => eden::enabling_owns(key),
            Some(Named::Cemu) => cemu::enabling_owns(key),
            _ => false,
        }
    }

    fn takes_presets(&self, target: &str) -> bool {
        matches!(named(target), Some(Named::Cemu))
    }

    fn game_content_problem(&self, target: &str, id: &str) -> Option<String> {
        matches!(named(target), Some(Named::Cemu)).then(|| cemu::game_content_problem(id))
    }
}

/// The targets that have a named adapter, by the name the intent gives them.
enum Named {
    Dolphin,
    Pcsx2,
    Duckstation,
    Eden,
    Cemu,
    Azahar,
    RetroArch,
    Ryubing,
    EmuDeck,
    EsDe,
}

fn named(target: &str) -> Option<Named> {
    match target {
        "dolphin" => Some(Named::Dolphin),
        "pcsx2" => Some(Named::Pcsx2),
        "duckstation" => Some(Named::Duckstation),
        "eden" => Some(Named::Eden),
        "cemu" => Some(Named::Cemu),
        "azahar" => Some(Named::Azahar),
        "retroarch" => Some(Named::RetroArch),
        "ryubing" => Some(Named::Ryubing),
        "emudeck" => Some(Named::EmuDeck),
        "esde" => Some(Named::EsDe),
        _ => None,
    }
}
