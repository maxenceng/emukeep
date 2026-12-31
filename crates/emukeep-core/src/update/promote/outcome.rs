//! What a run of `update` did to each emulator, as a person reads it.

use std::fmt::Write as _;

use super::others::OtherFlatpaks;

/// What became of one emulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Promoted and applied.
    Updated {
        from: String,
        to: String,
        /// Where the build is from and how it was verified.
        source: String,
    },
    /// The candidate is the build installed: nothing to do.
    Current(String),
    /// `check-update` found entries the candidate would not keep: these keys.
    HeldBack(Vec<String>),
    /// `check-update` could not tell, and `--accept-inconclusive` was not given.
    Inconclusive(String),
    /// Not updated, and no failure: `check-update` refused the candidate, or it is older.
    NoUpdate(String),
    /// It runs, or whether it runs cannot be told.
    Running(String),
    /// emukeep does not update it.
    NotUpdated(String),
    /// Something went wrong; whatever was changed was put back unless the reason says not.
    Failed(String),
    /// Ctrl-C or SIGTERM came; the previous build and config are back.
    Interrupted(String),
}

impl Outcome {
    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Failed(_) | Self::Interrupted(_))
    }
}

/// One emulator's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub emulator: String,
    pub outcome: Outcome,
}

/// A whole run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// Why nothing was done at all: a frontend runs.
    pub postponed: Option<String>,
    pub emulators: Vec<Done>,
    /// The installed Flatpak apps emukeep does not promote, when every target was gone through.
    pub other_flatpaks: OtherFlatpaks,
    /// What went wrong outside any emulator and did not stop the run.
    pub notes: Vec<String>,
}

impl UpdateReport {
    /// Whether the run counts for the schedule: it was not postponed and no emulator failed. One
    /// that `check-update` held back is no failure.
    pub fn good(&self) -> bool {
        self.postponed.is_none() && !self.emulators.iter().any(|done| done.outcome.is_failure())
    }

    /// 0 unless an emulator failed.
    pub fn exit_code(&self) -> u8 {
        u8::from(self.emulators.iter().any(|done| done.outcome.is_failure()))
    }

    /// The report as a person reads it.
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
