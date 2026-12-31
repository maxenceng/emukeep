//! The doctor context: what each feature needs, checked before it is used.
//!
//! [`examine`] runs every check on a [`Machine`] and returns a [`Report`], grouped per
//! [`Feature`]; nothing is written. `emukeep doctor` prints the whole report, and every command
//! goes through [`Report::gate`] for its own feature first. `doctor` reads every other context
//! and none reads it.

use std::ffi::OsString;
use std::path::Path;

use crate::adapters::{Adapter, AdapterRegistry, EsDeAdapter, ProcessList};
use crate::apply::Admission;
use crate::display::Matched;
use crate::intent::{self, Intent, Target, TargetCatalog};

pub use import::ImportTools;
pub use pads::{AutoMapFinding, AutoMapState};
pub use render::{check_text, json, text};
pub use sdl::{SdlFinding, SdlInstall, SdlResult};
pub use update::{FLATPAK_MINIMUM, RuntimeNeed, UpdateTools, tip_runtime};

mod display;
mod first_run;
mod import;
mod import_ps3;
mod import_ps4;
mod import_switch;
mod import_wiiu;
mod merge_discs;
mod pads;
mod render;
mod sdl;
mod targets;
mod translations;
mod update;

/// What `doctor` examines: where the intent dir is, the adapters and what runs.
pub struct Machine<'a> {
    /// `--intent`, when given.
    pub intent_flag: Option<&'a Path>,
    /// Looks up an environment variable, so a test never reads the real one.
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    pub adapters: &'a dyn AdapterSource,
    pub processes: &'a dyn ProcessList,
    /// What reading EmuDeck's AutoMap found, which the command that runs `doctor` reads and hands
    /// in: this context reads no frontend itself.
    pub automap: AutoMapFinding,
    /// What loading a target's SDL3 found, asked for each target of the intent with its adapter:
    /// the command that runs `doctor` loads the library, so this context names no `controllers`
    /// type. Whether it loads is only asked once the intent has loaded.
    pub sdl: &'a dyn Fn(&str, &dyn Adapter) -> SdlFinding,
    /// The display profile the machine's display matches in the loaded intent, `None` when there
    /// is nothing to choose (no profile and none forced), or why the forced one is refused: the
    /// command that runs `doctor` detects the display and hands in the matching, as this context
    /// reads no display.
    pub display: &'a dyn Fn(&Intent) -> Result<Option<Matched>, String>,
    /// What the machine has of the tools a probe needs, asked only when the intent names an
    /// emulator: the command that runs `doctor` hands in the machine's.
    pub update: &'a dyn UpdateTools,
    /// What the machine has for `import`: the systems that have an importer and the tools it
    /// uses. The command that runs `doctor` hands it in.
    pub import: &'a dyn ImportTools,
}

/// The adapters, as `doctor` reaches them: the catalog the intent loads with, and the adapter of
/// each target. The [`AdapterRegistry`] is the one there is; a test hands in its own.
pub trait AdapterSource: TargetCatalog {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>>;

    /// The ES-DE adapter of the machine, whether or not the intent names it: `merge-discs` reads
    /// ES-DE's own folders. A source with none has no ES-DE to check.
    fn esde(&self) -> Option<EsDeAdapter> {
        None
    }

    /// The Eden adapter of the machine, whether or not the intent names it: `import` places
    /// Switch updates and DLC where Eden looks. A source with none has no Eden to check.
    fn eden(&self) -> Option<crate::adapters::EdenAdapter> {
        None
    }

    /// RPCS3 on the machine: `import` installs PS3 packages with it. A source with none has no
    /// RPCS3 to check.
    fn rpcs3(&self) -> Option<crate::adapters::Rpcs3> {
        None
    }

    /// shadPS4 on the machine: `import` places PS4 games where its settings say. A source with
    /// none has no shadPS4 to check.
    fn shadps4(&self) -> Option<crate::adapters::Shadps4> {
        None
    }

    /// Cemu on the machine: `import` installs Wii U titles where its settings say. A source with
    /// none has no Cemu to check.
    fn cemu(&self) -> Option<crate::adapters::CemuAdapter> {
        None
    }
}

impl AdapterSource for AdapterRegistry {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        AdapterRegistry::adapter(self, name, target)
    }

    fn esde(&self) -> Option<EsDeAdapter> {
        Some(AdapterRegistry::esde(self))
    }

    fn eden(&self) -> Option<crate::adapters::EdenAdapter> {
        Some(AdapterRegistry::eden(self))
    }

    fn rpcs3(&self) -> Option<crate::adapters::Rpcs3> {
        Some(AdapterRegistry::rpcs3(self))
    }

    fn shadps4(&self) -> Option<crate::adapters::Shadps4> {
        Some(AdapterRegistry::shadps4(self))
    }

    fn cemu(&self) -> Option<crate::adapters::CemuAdapter> {
        Some(AdapterRegistry::cemu(self))
    }
}

/// A part of emukeep, by what it needs from the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
///
/// Each command gates on its own feature, so a check one command needs never stops another: a
/// check several features need (a target's install) is listed under each of them.
pub enum Feature {
    /// `apply` and `prune`: they write the intent into the targets' configs.
    Apply,
    /// `launch`: applies the display profile and layouts, then starts one game.
    Launch,
    /// `pads`: points controller bindings at the pads connected.
    Pads,
    /// `check-update` and `update`.
    Update,
    Import,
    MergeDiscs,
}

impl Feature {
    pub const ALL: [Self; 6] = [
        Self::Apply,
        Self::Launch,
        Self::Pads,
        Self::Update,
        Self::Import,
        Self::MergeDiscs,
    ];

    /// The commands of the feature, as the report heads them.
    pub fn label(self) -> &'static str {
        match self {
            Self::Apply => "apply / prune",
            Self::Launch => "launch",
            Self::Pads => "pads",
            Self::Update => "check-update / update",
            Self::Import => "import",
            Self::MergeDiscs => "merge-discs",
        }
    }

    /// A stable name for machines, as `--json` writes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Launch => "launch",
            Self::Pads => "pads",
            Self::Update => "update",
            Self::Import => "import",
            Self::MergeDiscs => "merge-discs",
        }
    }
}

/// How a check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Ready,
    /// Reported; the feature still runs.
    Warning,
    /// The feature refuses to run.
    Missing,
}

/// One requirement of one feature, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// What is checked, such as `install of rpcs3`.
    pub name: String,
    /// The target the check is about; `None` for a check of the whole machine or intent.
    pub target: Option<String>,
    pub status: Status,
    /// What was found, or what is missing.
    pub detail: String,
    /// More lines of what was found, such as each problem the intent loader reported.
    pub messages: Vec<String>,
    /// How to fix a warning or a missing check.
    pub fix: Option<String>,
}

impl Check {
    fn new(name: impl Into<String>, status: Status, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            target: None,
            status,
            detail: detail.into(),
            messages: Vec::new(),
            fix: None,
        }
    }

    fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    fn of(mut self, target: &str) -> Self {
        self.target = Some(target.to_owned());
        self
    }
}

/// Whether the intent uses a feature, and its checks when it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Usage {
    Used(Vec<Check>),
    NotUsed,
    /// The intent did not load, so which features it uses is not known.
    NotKnown,
}

/// The targets a command acts on, which [`Report::gate`] checks it against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Targets<'a> {
    /// Every target the intent names, as `apply` writes them all.
    All,
    /// One target, as `launch` starts one game: another target's missing check does not stop it.
    One(&'a str),
    /// No target at the gate: the command takes each target's checks itself, as `apply` does so
    /// that one target with no install is skipped and not a stop for the others. Only the
    /// checks about no target stop it.
    Each,
}

impl Targets<'_> {
    /// Whether `check` is about these targets; a check about no target is about every command.
    fn cover(self, check: &Check) -> bool {
        match (self, check.target.as_deref()) {
            (_, None) | (Self::All, Some(_)) => true,
            (Self::One(name), Some(target)) => name == target,
            (Self::Each, Some(_)) => false,
        }
    }
}

/// Whether a command of a feature may run, as [`Report::gate`] decides.
#[derive(Debug)]
pub enum Gate<'a> {
    /// It runs on `intent`; each warning is printed first.
    Go {
        warnings: Vec<&'a Check>,
        intent: &'a Intent,
    },
    /// It does not run; each missing check is printed, as `doctor` prints it.
    Stop { missing: Vec<&'a Check> },
}

/// What the checks of `launch` say of its one target. `launch` alone goes on despite a missing
/// check, since it never blocks play: it is given the intent whenever it loaded, with what is
/// missing for it to log and skip the steps that need it. Every other command goes through
/// [`Report::gate`], which gives the intent only when nothing is missing.
#[derive(Debug)]
pub struct LaunchGate<'a> {
    pub missing: Vec<&'a Check>,
    pub intent: Option<&'a Intent>,
}

/// What `doctor` found: the intent dir, then each feature.
#[derive(Debug)]
pub struct Report {
    intent_check: Check,
    intent: Option<Intent>,
    features: Vec<(Feature, Usage)>,
}

impl Report {
    /// Whether the intent dir was found and loads: every feature needs it.
    pub fn intent(&self) -> &Check {
        &self.intent_check
    }

    /// The gate of `launch` for `target`, which lets it go on despite a missing check.
    pub fn launch_gate(&self, target: &str) -> LaunchGate<'_> {
        let missing = match self.gate(Feature::Launch, Targets::One(target)) {
            Gate::Go { .. } => Vec::new(),
            Gate::Stop { missing } => missing,
        };
        LaunchGate {
            missing,
            intent: self.intent.as_ref(),
        }
    }

    pub fn usage(&self, feature: Feature) -> &Usage {
        self.features
            .iter()
            .find(|(f, _)| *f == feature)
            .map(|(_, usage)| usage)
            .unwrap_or(&Usage::NotKnown)
    }

    /// Every feature in report order, with its usage.
    pub fn features(&self) -> &[(Feature, Usage)] {
        &self.features
    }

    /// Whether a command of `feature` acting on `targets` may run: not without the intent, nor
    /// with a check of its feature about those targets missing. A feature the intent does not use
    /// has no check to stop it.
    pub fn gate(&self, feature: Feature, targets: Targets<'_>) -> Gate<'_> {
        let Some(intent) = &self.intent else {
            return Gate::Stop {
                missing: vec![&self.intent_check],
            };
        };
        let checks = match self.usage(feature) {
            Usage::Used(checks) => checks.as_slice(),
            Usage::NotUsed | Usage::NotKnown => &[],
        };
        let with = |status| {
            checks
                .iter()
                .filter(move |c: &&Check| c.status == status && targets.cover(c))
        };
        let missing: Vec<&Check> = with(Status::Missing).collect();
        if missing.is_empty() {
            Gate::Go {
                warnings: with(Status::Warning).collect(),
                intent,
            }
        } else {
            Gate::Stop { missing }
        }
    }

    /// What the checks of `apply` say of one target, as the apply run reads them: the missing
    /// ones stop it, the warnings are reported with its outcome. `apply` takes this per target,
    /// so a target with no install does not stop another.
    pub fn admission(&self, target: &str) -> Admission {
        let say = |check: &&Check| match &check.fix {
            Some(fix) => format!("{}: {} (fix: {fix})", check.name, check.detail),
            None => format!("{}: {}", check.name, check.detail),
        };
        match self.gate(Feature::Apply, Targets::One(target)) {
            Gate::Go { warnings, .. } => Admission::Go {
                warnings: warnings.iter().map(say).collect(),
            },
            Gate::Stop { missing } => Admission::Stop {
                missing: missing.iter().map(say).collect(),
            },
        }
    }

    /// Whether every feature the intent uses can run: the intent loads and no check of a used
    /// feature is missing. Warnings do not count.
    pub fn is_ready(&self) -> bool {
        self.intent_check.status != Status::Missing
            && self.features.iter().all(|(_, usage)| match usage {
                Usage::Used(checks) => checks.iter().all(|c| c.status != Status::Missing),
                Usage::NotUsed | Usage::NotKnown => true,
            })
    }
}

/// Runs every check. Nothing is written.
pub fn examine(machine: &Machine<'_>) -> Report {
    let (intent_check, intent) = check_intent(machine);
    // Run once, listed under every feature that writes the targets' configs.
    let target_checks = intent
        .as_ref()
        .and_then(|intent| targets::checks(machine, intent));
    // Asked once, listed under the two features that list the pads.
    let sdl_checks = intent
        .as_ref()
        .map(|intent| sdl::checks(machine, intent))
        .unwrap_or_default();
    // Listed under the two features that choose by the display.
    let display_checks: Vec<Check> = intent
        .as_ref()
        .and_then(|intent| display::check((machine.display)(intent)))
        .into_iter()
        .collect();
    let features = Feature::ALL
        .into_iter()
        .map(|feature| {
            let usage = match (&intent, feature) {
                (None, _) => Usage::NotKnown,
                // `pads` is about the machine's pads whichever targets the intent names, so what
                // can undo its fixes is reported either way.
                (Some(_), Feature::Pads) => Usage::Used(
                    target_checks
                        .iter()
                        .flatten()
                        .cloned()
                        .chain(pads::checks(&machine.automap))
                        .chain(sdl_checks.iter().cloned())
                        .collect(),
                ),
                (Some(_), Feature::Launch) => {
                    target_checks.clone().map_or(Usage::NotUsed, |checks| {
                        Usage::Used(
                            checks
                                .into_iter()
                                .chain(sdl_checks.iter().cloned())
                                .chain(display_checks.iter().cloned())
                                .collect(),
                        )
                    })
                }
                (Some(intent), Feature::Apply) => {
                    target_checks.clone().map_or(Usage::NotUsed, |checks| {
                        Usage::Used(
                            checks
                                .into_iter()
                                .chain(sdl::for_apply(machine, intent, &sdl_checks))
                                .chain(display_checks.iter().cloned())
                                .collect(),
                        )
                    })
                }
                (Some(intent), Feature::Update) => {
                    update::checks(machine, intent).map_or(Usage::NotUsed, Usage::Used)
                }
                (Some(intent), Feature::MergeDiscs) => {
                    merge_discs::checks(machine, intent).map_or(Usage::NotUsed, Usage::Used)
                }
                (Some(intent), Feature::Import) => {
                    import::checks(machine, intent).map_or(Usage::NotUsed, Usage::Used)
                }
            };
            (feature, usage)
        })
        .collect();
    Report {
        intent_check,
        intent,
        features,
    }
}

const INTENT_CHECK: &str = "intent dir";

/// The intent alone, for a command that only reads it and so runs none of the checks; the check
/// `doctor` reports when it cannot be read.
pub fn load_intent(
    intent_flag: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
    catalog: &dyn TargetCatalog,
) -> Result<Intent, Box<Check>> {
    let (check, intent) = read_intent(intent_flag, env, catalog);
    intent.ok_or_else(|| Box::new(check))
}

fn check_intent(machine: &Machine<'_>) -> (Check, Option<Intent>) {
    read_intent(machine.intent_flag, machine.env, machine.adapters)
}

fn read_intent(
    intent_flag: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
    catalog: &dyn TargetCatalog,
) -> (Check, Option<Intent>) {
    let dir = match intent::locate(intent_flag, env) {
        Ok(dir) => dir,
        Err(err) => {
            let check = Check::new(INTENT_CHECK, Status::Missing, err.to_string())
                .fix("create the intent dir, or point --intent or EMUKEEP_INTENT at it");
            return (check, None);
        }
    };
    match intent::load(&dir.path, catalog) {
        Ok(intent) => {
            let check = Check::new(INTENT_CHECK, Status::Ready, dir.path.display().to_string());
            (check, Some(intent))
        }
        Err(problems) => {
            let mut check = Check::new(
                INTENT_CHECK,
                Status::Missing,
                format!("{} does not load", dir.path.display()),
            )
            .fix("fix each problem above in the intent dir");
            check.messages = problems.iter().map(ToString::to_string).collect();
            (check, None)
        }
    }
}
