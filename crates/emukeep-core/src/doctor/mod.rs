//! The doctor context: what each feature needs, checked before it is used.
//!
//! [`examine`] runs every check on a [`Machine`] and returns a [`Report`], grouped per
//! [`Feature`]; nothing is written. `emukeep doctor` prints the whole report, and every command
//! goes through [`Report::gate`] for its own feature first. `doctor` reads every other context
//! and none reads it.

use std::ffi::OsString;
use std::path::Path;

use crate::adapters::{Adapter, AdapterRegistry, ProcessList};
use crate::intent::{self, Intent, Target, TargetCatalog};

pub use render::{check_text, json, text};

mod apply;
mod render;
mod translations;

/// What `doctor` examines: where the intent dir is, the adapters and what runs.
pub struct Machine<'a> {
    /// `--intent`, when given.
    pub intent_flag: Option<&'a Path>,
    /// Looks up an environment variable, so a test never reads the real one.
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    pub adapters: &'a dyn AdapterSource,
    pub processes: &'a dyn ProcessList,
}

/// The adapters, as `doctor` reaches them: the catalog the intent loads with, and the adapter of
/// each target. The [`AdapterRegistry`] is the one there is; a test hands in its own.
pub trait AdapterSource: TargetCatalog {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>>;
}

impl AdapterSource for AdapterRegistry {
    fn adapter(&self, name: &str, target: &Target) -> Option<Box<dyn Adapter>> {
        AdapterRegistry::adapter(self, name, target)
    }
}

/// A part of emukeep, by what it needs from the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// `apply`, `launch` and `pads`: they write the intent into the targets' configs.
    Apply,
    /// `check-update` and `update`.
    Update,
    Import,
    MergeDiscs,
}

impl Feature {
    pub const ALL: [Self; 4] = [Self::Apply, Self::Update, Self::Import, Self::MergeDiscs];

    /// The commands of the feature, as the report heads them.
    pub fn label(self) -> &'static str {
        match self {
            Self::Apply => "apply / launch / pads",
            Self::Update => "check-update / update",
            Self::Import => "import",
            Self::MergeDiscs => "merge-discs",
        }
    }

    /// A stable name for machines, as `--json` writes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Apply => "apply",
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

    /// Whether a command of `feature` may run: not without the intent, nor with a check of its
    /// feature missing. A feature the intent does not use has no check to stop it.
    pub fn gate(&self, feature: Feature) -> Gate<'_> {
        let Some(intent) = &self.intent else {
            return Gate::Stop {
                missing: vec![&self.intent_check],
            };
        };
        let checks = match self.usage(feature) {
            Usage::Used(checks) => checks.as_slice(),
            Usage::NotUsed | Usage::NotKnown => &[],
        };
        let with = |status| checks.iter().filter(move |c: &&Check| c.status == status);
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
    let features = Feature::ALL
        .into_iter()
        .map(|feature| {
            let usage = match &intent {
                None => Usage::NotKnown,
                Some(intent) => match feature {
                    Feature::Apply => apply::usage(machine, intent),
                    // Their checks arrive with the features; until then nothing uses them.
                    Feature::Update | Feature::Import | Feature::MergeDiscs => Usage::NotUsed,
                },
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

fn check_intent(machine: &Machine<'_>) -> (Check, Option<Intent>) {
    let dir = match intent::locate(machine.intent_flag, machine.env) {
        Ok(dir) => dir,
        Err(err) => {
            let check = Check::new(INTENT_CHECK, Status::Missing, err.to_string())
                .fix("create the intent dir, or point --intent or EMUKEEP_INTENT at it");
            return (check, None);
        }
    };
    match intent::load(&dir.path, machine.adapters) {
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
