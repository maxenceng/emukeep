use std::fmt::Write as _;

use super::others::OtherFlatpaks;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Updated {
        from: String,
        to: String,
        source: String,
    },
    Current(String),
    HeldBack(Vec<String>),
    Inconclusive(String),
    NoUpdate(String),
    Running(String),
    NotUpdated(String),
    Failed(String),
    Interrupted(String),
}

impl Outcome {
    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Failed(_) | Self::Interrupted(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub emulator: String,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateReport {
    pub postponed: Option<String>,
    pub emulators: Vec<Done>,
    pub other_flatpaks: OtherFlatpaks,
    pub notes: Vec<String>,
}

impl UpdateReport {
    pub fn good(&self) -> bool {
        self.postponed.is_none() && !self.emulators.iter().any(|done| done.outcome.is_failure())
    }

    pub fn exit_code(&self) -> u8 {
        u8::from(self.emulators.iter().any(|done| done.outcome.is_failure()))
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some(why) = &self.postponed {
            let _ = writeln!(out, "postponed: {why}");
            return out;
        }
        for done in &self.emulators {
            let name = &done.emulator;
            let line = match &done.outcome {
                Outcome::Updated { from, to, source } => {
                    format!("{name}: updated from {from} to {to} ({source})")
                }
                Outcome::Current(why) => format!("{name}: up to date: {why}"),
                Outcome::HeldBack(keys) => format!(
                    "{name}: held back: the candidate would not keep {}",
                    keys.join(", ")
                ),
                Outcome::Inconclusive(why) => format!(
                    "{name}: held back: check-update could not tell ({why}); --accept-inconclusive updates anyway"
                ),
                Outcome::NoUpdate(why) => format!("{name}: not updated: {why}"),
                Outcome::Running(why) => format!("{name}: skipped: {why}"),
                Outcome::NotUpdated(why) => format!("{name}: not updated by emukeep: {why}"),
                Outcome::Failed(why) => format!("{name}: failed: {why}"),
                Outcome::Interrupted(why) => format!("{name}: interrupted: {why}"),
            };
            out.push_str(&line);
            out.push('\n');
        }
        for app in &self.other_flatpaks.listed {
            let _ = writeln!(out, "flatpak {}: not updated by emukeep", app.line());
        }
        for withheld in &self.other_flatpaks.withheld {
            let _ = writeln!(
                out,
                "flatpak {}: not updated by emukeep: {}",
                withheld.app.line(),
                withheld.why
            );
        }
        for note in &self.notes {
            let _ = writeln!(out, "note: {note}");
        }
        out
    }
}
