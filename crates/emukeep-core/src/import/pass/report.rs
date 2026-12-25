//! What a pass did, as the command prints it and the notification says it.

use std::fmt::Write as _;

/// One item that could not be imported, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub name: String,
    pub reason: String,
}

/// A whole run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// Another import held the lock: nothing was done.
    pub busy: bool,
    /// Why the run did not start, when it did not: a path that is in no watch folder, a partial
    /// download, a system with no importer.
    pub refused: Option<String>,
    /// What was imported.
    pub done: Vec<String>,
    /// What was already in the library: its source went to the Trash.
    pub skipped: Vec<String>,
    pub failed: Vec<Failure>,
    /// What is not as it should be and was gone past: a file left where it is because no Trash
    /// could take it, a log that cannot be written, `notify-send` missing.
    pub warnings: Vec<String>,
    /// The systems whose items wait for a later run, each with why: their items are left as they
    /// are.
    pub waiting: Vec<String>,
    /// The systems with a watch folder and no importer: their folders are left as they are.
    pub unsupported: Vec<String>,
    /// What `merge-discs` said after the pass, when it said anything.
    pub merge: Option<String>,
    /// Whether the run was interrupted: what was not reached is where it was.
    pub interrupted: bool,
}

impl Report {
    pub(super) fn refused(why: impl Into<String>) -> Self {
        Self {
            refused: Some(why.into()),
            ..Self::default()
        }
    }

    /// Whether the run went without a refusal. An item that failed is reported and recoverable
    /// from the failed folder: it does not fail the run.
    pub fn succeeded(&self) -> bool {
        self.refused.is_none()
    }

    /// Whether anything was imported, skipped or failed.
    pub fn happened(&self) -> bool {
        !(self.done.is_empty() && self.skipped.is_empty() && self.failed.is_empty())
    }

    /// The title and the body of the notification: how many are done and failed, each item, and
    /// what to do to see the games. `None` when nothing happened.
    pub fn notification(&self) -> Option<(String, String)> {
        if !self.happened() {
            return None;
        }
        let done = self.done.len() + self.skipped.len();
        let mut title = format!("Game import: {done} done");
        if !self.failed.is_empty() {
            let _ = write!(title, ", {} failed", self.failed.len());
        }
        let mut body: Vec<String> = self
            .done
            .iter()
            .chain(&self.skipped)
            .map(|line| format!("\u{2714} {line}"))
            .chain(
                self.failed
                    .iter()
                    .map(|failure| format!("\u{2718} {}: {}", failure.name, failure.reason)),
            )
            .chain(self.warnings.iter().map(|line| format!("\u{26A0} {line}")))
            .collect();
        if done > 0 {
            body.push(String::new());
            body.push("Restart ES-DE (or Rescan its library) to see new games.".to_owned());
        }
        Some((title, truncated(&body.join("\n"), 1500)))
    }
}

/// `text` cut to at most `limit` characters.
fn truncated(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// The report as text for a person.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    if report.busy {
        out.push_str("another import is running\n");
        return out;
    }
    if let Some(why) = &report.refused {
        let _ = writeln!(out, "refused  {why}");
        return out;
    }
    for line in &report.done {
        let _ = writeln!(out, "done     {line}");
    }
    for line in &report.skipped {
        let _ = writeln!(out, "skipped  {line}");
    }
    for failure in &report.failed {
        let _ = writeln!(out, "failed   {}: {}", failure.name, failure.reason);
    }
    for line in &report.warnings {
        let _ = writeln!(out, "warning  {line}");
    }
    for line in &report.waiting {
        let _ = writeln!(out, "waiting  {line}");
    }
    for system in &report.unsupported {
        let _ = writeln!(
            out,
            "{system}: not supported yet, its folder is left as it is"
        );
    }
    if let Some(merge) = &report.merge {
        let _ = writeln!(out, "merge-discs: {}", merge.trim_end());
    }
    if report.interrupted {
        out.push_str("interrupted: what was not reached is where it was\n");
    }
    if !report.happened() && report.warnings.is_empty() && report.waiting.is_empty() {
        out.push_str("nothing to import\n");
    }
    out
}
