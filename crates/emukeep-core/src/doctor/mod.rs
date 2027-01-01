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

pub struct Machine<'a> {
    pub intent_flag: Option<&'a Path>,
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    pub adapters: &'a dyn AdapterSource,
    pub processes: &'a dyn ProcessList,
    pub automap: AutoMapFinding,
    pub sdl: &'a dyn Fn(&str, &dyn Adapter) -> SdlFinding,
    pub display: &'a dyn Fn(&Intent) -> Result<Option<Matched>, String>,
    pub update: &'a dyn UpdateTools,
    pub import: &'a dyn ImportTools,
}

pub trait AdapterSource: TargetCatalog {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>>;

    fn esde(&self) -> Option<EsDeAdapter> {
        None
    }

    fn eden(&self) -> Option<crate::adapters::EdenAdapter> {
        None
    }

    fn rpcs3(&self) -> Option<crate::adapters::Rpcs3> {
        None
    }

    fn shadps4(&self) -> Option<crate::adapters::Shadps4> {
        None
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Apply,
    Launch,
    Pads,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Ready,
    Warning,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub target: Option<String>,
    pub status: Status,
    pub detail: String,
    pub messages: Vec<String>,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Usage {
    Used(Vec<Check>),
    NotUsed,
    NotKnown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Targets<'a> {
    All,
    One(&'a str),
    Each,
}

impl Targets<'_> {
    fn cover(self, check: &Check) -> bool {
        match (self, check.target.as_deref()) {
            (_, None) | (Self::All, Some(_)) => true,
            (Self::One(name), Some(target)) => name == target,
            (Self::Each, Some(_)) => false,
        }
    }
}

#[derive(Debug)]
pub enum Gate<'a> {
    Go {
        warnings: Vec<&'a Check>,
        intent: &'a Intent,
    },
    Stop {
        missing: Vec<&'a Check>,
    },
}

#[derive(Debug)]
pub struct LaunchGate<'a> {
    pub missing: Vec<&'a Check>,
    pub intent: Option<&'a Intent>,
}

#[derive(Debug)]
pub struct Report {
    intent_check: Check,
    intent: Option<Intent>,
    features: Vec<(Feature, Usage)>,
}

impl Report {
    pub fn intent(&self) -> &Check {
        &self.intent_check
    }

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

    pub fn features(&self) -> &[(Feature, Usage)] {
        &self.features
    }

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

    pub fn is_ready(&self) -> bool {
        self.intent_check.status != Status::Missing
            && self.features.iter().all(|(_, usage)| match usage {
                Usage::Used(checks) => checks.iter().all(|c| c.status != Status::Missing),
                Usage::NotUsed | Usage::NotKnown => true,
            })
    }
}

pub fn examine(machine: &Machine<'_>) -> Report {
    let (intent_check, intent) = check_intent(machine);
    let target_checks = intent
        .as_ref()
        .and_then(|intent| targets::checks(machine, intent));
    let sdl_checks = intent
        .as_ref()
        .map(|intent| sdl::checks(machine, intent))
        .unwrap_or_default();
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
