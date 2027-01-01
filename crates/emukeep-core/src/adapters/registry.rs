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
use super::rpcs3::{self, Rpcs3Adapter};
use super::ryubing::{self, RyubingAdapter};
use super::shadps4::{self, Shadps4Adapter};
use crate::intent::{AdapterKind, NativeKey, SemanticEntry, Target, TargetCatalog, TargetKind};
use crate::layout::Motion;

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

    /// The names of the targets that have an adapter of their own; any other name is a generic
    /// target.
    pub fn named_targets() -> impl Iterator<Item = &'static str> {
        NAMED.iter().map(|(name, _)| *name)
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
            (TargetKind::Emulator, Some(Named::Rpcs3)) => {
                Some(Box::new(Rpcs3Adapter::new(name, target, self.host.clone())))
            }
            (TargetKind::Emulator, Some(Named::Shadps4)) => Some(Box::new(Shadps4Adapter::new(
                name,
                target,
                self.host.clone(),
            ))),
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

    /// The adapter of the named emulator `name` (`dolphin`, `retroarch`...) whether or not the
    /// intent names it: `merge-discs` asks whether the emulator of a system runs. `None` for a name
    /// that is no named emulator.
    pub fn emulator(&self, name: &str) -> Option<Box<dyn Adapter>> {
        let named = named(name)?;
        matches!(
            named,
            Named::Dolphin
                | Named::Pcsx2
                | Named::Duckstation
                | Named::Eden
                | Named::Cemu
                | Named::Azahar
                | Named::RetroArch
                | Named::Ryubing
        )
        .then(|| self.adapter(name, &Target::bare(TargetKind::Emulator)))
        .flatten()
    }

    /// The ES-DE adapter of this machine, whether or not the intent names it.
    pub fn esde(&self) -> EsDeAdapter {
        EsDeAdapter::new("esde", self.host.clone())
    }

    /// The Eden adapter of this machine, whether or not the intent names it: `import` places
    /// Switch updates and DLC where Eden looks for them.
    pub fn eden(&self) -> EdenAdapter {
        EdenAdapter::with_runtime("eden", self.host.clone(), self.appimages.clone())
    }

    /// The Cemu adapter of this machine, whether or not the intent names it: `import` installs
    /// Wii U titles where its settings say.
    pub fn cemu(&self) -> CemuAdapter {
        CemuAdapter::with_runtime("cemu", self.host.clone(), self.appimages.clone())
    }

    /// RPCS3 on this machine, whether or not the intent names it: `import` installs PS3 packages
    /// with it and asks which disc images it boots.
    pub fn rpcs3(&self) -> super::Rpcs3 {
        super::Rpcs3::new(self.host.clone())
    }

    /// shadPS4 on this machine, whether or not the intent names it: `import` places PS4 games,
    /// updates and DLC where its settings say.
    pub fn shadps4(&self) -> super::Shadps4 {
        super::Shadps4::new(self.host.clone())
    }

    /// The RetroArch adapter of this machine, whether or not the intent names it.
    pub fn retroarch(&self) -> RetroArchAdapter {
        RetroArchAdapter::with_runtime("retroarch", self.host.clone(), self.appimages.clone())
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
            | Named::Ryubing
            | Named::Rpcs3
            | Named::Shadps4 => AdapterKind::Emulator,
            Named::EmuDeck | Named::EsDe => AdapterKind::Frontend,
        })
    }

    /// ES-DE takes content files only.
    fn takes_native_entries(&self, target: &str) -> bool {
        !matches!(named(target), Some(Named::EsDe))
    }

    /// EmuDeck copies some `settings.json` keys into `settings.sh`.
    fn twin(&self, target: &str, key: &NativeKey) -> Result<Option<NativeKey>, String> {
        match named(target) {
            Some(Named::EmuDeck) => {
                let tables = super::version::emudeck().map_err(|err| err.to_string())?;
                Ok(tables.twin(key).cloned())
            }
            _ => Ok(None),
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
            Some(Named::EmuDeck | Named::EsDe | Named::Rpcs3 | Named::Shadps4) | None => Vec::new(),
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
            Named::Rpcs3 => rpcs3::game_id_problem(id),
            Named::Shadps4 => shadps4::game_id_problem(id),
            Named::EmuDeck | Named::EsDe => None,
        }
    }

    fn layout_renderers(&self, system: &str) -> Option<Vec<String>> {
        Some(
            layout_targets(system)
                .into_iter()
                .map(|(target, _)| target.to_owned())
                .collect(),
        )
    }

    fn layout_game_id_problem(&self, system: &str, id: &str) -> Option<String> {
        let mut problems = Vec::new();
        for (target, _) in layout_targets(system) {
            problems.push(self.game_id_problem(target, id)?);
        }
        problems.into_iter().next()
    }

    fn layout_motion_problem(&self, system: &str, motion: Motion) -> Option<String> {
        layout_targets(system)
            .into_iter()
            .find(|(_, sources)| !sources.contains(&motion))
            .map(|(target, sources)| {
                format!(
                    "{target} cannot read motion from \"{}\": expected {}",
                    motion.name(),
                    Motion::names(sources)
                )
            })
    }

    fn game_key_problem(&self, target: &str, key: &NativeKey) -> Option<String> {
        match named(target)? {
            Named::Eden => eden::game_key_problem(key),
            Named::Azahar => azahar::game_key_problem(key),
            Named::Ryubing => ryubing::game_key_problem(key),
            Named::Rpcs3 => rpcs3::game_key_problem(key),
            Named::Shadps4 => shadps4::game_key_problem(key),
            _ => None,
        }
    }

    /// RPCS3 and shadPS4 keep their settings in files an intent written before they had adapters of
    /// their own declares, and still does.
    /// The targets whose adapter answers `false` to [`Adapter::can_probe`].
    fn probes(&self, target: &str) -> bool {
        !matches!(named(target), Some(Named::Rpcs3 | Named::Shadps4))
    }

    fn declares_paths(&self, target: &str) -> bool {
        matches!(named(target), Some(Named::Rpcs3 | Named::Shadps4))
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

    fn semantic_presets(&self, target: &str, entry: SemanticEntry<'_>) -> Vec<String> {
        match named(target) {
            Some(Named::Cemu) => cemu::owned_presets(entry),
            _ => Vec::new(),
        }
    }

    fn game_content_problem(&self, target: &str, id: &str) -> Option<String> {
        matches!(named(target), Some(Named::Cemu)).then(|| cemu::game_content_problem(id))
    }
}

/// Each named emulator that renders layouts: the systems it renders, by the names the intent gives
/// them, and the motion sources it reads. A new adapter that renders a layout is added here as
/// well as to [`NAMED`].
const LAYOUT_TARGETS: [(&str, &[&str], &[Motion]); 8] = [
    ("dolphin", dolphin::LAYOUT_SYSTEMS, dolphin::MOTION_SOURCES),
    ("pcsx2", pcsx2::LAYOUT_SYSTEMS, pcsx2::MOTION_SOURCES),
    (
        "duckstation",
        duckstation::LAYOUT_SYSTEMS,
        duckstation::MOTION_SOURCES,
    ),
    ("eden", eden::LAYOUT_SYSTEMS, eden::MOTION_SOURCES),
    ("cemu", cemu::LAYOUT_SYSTEMS, cemu::MOTION_SOURCES),
    ("azahar", azahar::LAYOUT_SYSTEMS, azahar::MOTION_SOURCES),
    (
        "retroarch",
        retroarch::LAYOUT_SYSTEMS,
        retroarch::MOTION_SOURCES,
    ),
    ("ryubing", ryubing::LAYOUT_SYSTEMS, ryubing::MOTION_SOURCES),
];

/// The named emulators that render a layout of `system`, each with the motion sources it reads.
fn layout_targets(system: &str) -> Vec<(&'static str, &'static [Motion])> {
    LAYOUT_TARGETS
        .iter()
        .filter(|(_, systems, _)| systems.contains(&system))
        .map(|(target, _, sources)| (*target, *sources))
        .collect()
}

#[derive(Clone, Copy)]
enum Named {
    Dolphin,
    Pcsx2,
    Duckstation,
    Eden,
    Cemu,
    Azahar,
    RetroArch,
    Ryubing,
    Rpcs3,
    Shadps4,
    EmuDeck,
    EsDe,
}

/// Whether `target` names an emulator emukeep has a full adapter for.
pub(crate) fn is_emulator(target: &str) -> bool {
    !matches!(named(target), None | Some(Named::EmuDeck | Named::EsDe))
}

/// Each target that has a named adapter, by the name the intent gives it.
const NAMED: [(&str, Named); 12] = [
    ("dolphin", Named::Dolphin),
    ("pcsx2", Named::Pcsx2),
    ("duckstation", Named::Duckstation),
    ("eden", Named::Eden),
    ("cemu", Named::Cemu),
    ("azahar", Named::Azahar),
    ("retroarch", Named::RetroArch),
    ("ryubing", Named::Ryubing),
    ("rpcs3", Named::Rpcs3),
    ("shadps4", Named::Shadps4),
    ("emudeck", Named::EmuDeck),
    ("esde", Named::EsDe),
];

fn named(target: &str) -> Option<Named> {
    NAMED
        .iter()
        .find(|(name, _)| *name == target)
        .map(|(_, named)| *named)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_says_a_target_probes_exactly_when_its_adapter_can() {
        let registry = AdapterRegistry::new(Path::new("/path/to/home"));
        let emulators = [
            "dolphin",
            "pcsx2",
            "duckstation",
            "eden",
            "cemu",
            "azahar",
            "retroarch",
            "ryubing",
            "rpcs3",
            "shadps4",
        ];
        for name in emulators {
            let adapter = registry
                .adapter(name, &Target::bare(TargetKind::Emulator))
                .expect("a named emulator");
            assert_eq!(registry.probes(name), adapter.can_probe(), "{name}");
            assert_eq!(
                adapter.flatpak_app().is_some(),
                adapter.can_probe(),
                "{name}: `update` guards the Flatpak of every emulator it can probe"
            );
        }
    }
}
