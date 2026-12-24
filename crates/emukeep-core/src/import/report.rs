//! What a `merge-discs` run did, or would do, as the command prints it.

use std::fmt::Write as _;

/// What happened to one thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A set moved into its `Game.m3u/` folder.
    Merged,
    /// Discs added to a set that already has its folder.
    Extended,
    /// Discs that look like one game and were left alone.
    Uncertain,
    /// A set, or a repair, left alone for a reason.
    Skipped,
    /// A leftover of an earlier merge put right.
    Repaired,
    /// Something to know that stops nothing: a file that is nowhere, a setting to add.
    Warning,
    /// A set whose merge failed and was put back as it was.
    PutBack,
}

/// One thing a run found: what it did to it (or would, on a dry run), and the details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub kind: Kind,
    /// What it is about: a set, a folder, a file.
    pub title: String,
    /// Why, or what else is worth knowing: a media file left because its new name is taken.
    pub notes: Vec<String>,
    /// Each change made, or on a dry run each change that would be.
    pub steps: Vec<String>,
}

impl Outcome {
    pub fn new(kind: Kind, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            notes: Vec::new(),
            steps: Vec::new(),
        }
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }
}

/// One ES-DE system's part of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemReport {
    pub system: String,
    /// Why no set of the system is merged, when none is.
    pub skipped: Option<String>,
    pub outcomes: Vec<Outcome>,
}

/// A whole run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// Why the run did not start, when it did not: ES-DE runs, ES-DE or its ROM folder is not
    /// found.
    pub refusal: Option<String>,
    pub dry_run: bool,
    /// Whether the run was interrupted: the sets not reached are left as they were.
    pub interrupted: bool,
    pub systems: Vec<SystemReport>,
}

impl Report {
    pub(super) fn refused(why: impl Into<String>) -> Self {
        Self {
            refusal: Some(why.into()),
            ..Self::default()
        }
    }

    /// Whether the run goes without a refusal and without a set put back. Uncertain sets and
    /// skipped systems alone do not fail it.
    pub fn succeeded(&self) -> bool {
        self.refusal.is_none()
            && !self.interrupted
            && !self
                .systems
                .iter()
                .flat_map(|system| &system.outcomes)
                .any(|outcome| outcome.kind == Kind::PutBack)
    }

    /// Every outcome of `kind`, over every system.
    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Outcome> {
        self.systems
            .iter()
            .flat_map(|system| &system.outcomes)
            .filter(move |outcome| outcome.kind == kind)
    }
}

/// The report as text for a person.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    if let Some(why) = &report.refusal {
        let _ = writeln!(out, "refused  {why}");
        return out;
    }
    let verb = |kind: Kind| match (kind, report.dry_run) {
        (Kind::Merged, false) => "merged",
        (Kind::Merged, true) => "would merge",
        (Kind::Extended, false) => "added discs to",
        (Kind::Extended, true) => "would add discs to",
        (Kind::Repaired, false) => "repaired",
        (Kind::Repaired, true) => "would repair",
        (Kind::Uncertain, _) => "uncertain",
        (Kind::Skipped, _) => "skipped",
        (Kind::Warning, _) => "warning",
        (Kind::PutBack, _) => "put back",
    };
    for system in &report.systems {
        match &system.skipped {
            Some(why) => {
                let _ = writeln!(out, "{}: skipped, {why}", system.system);
            }
            None if system.outcomes.is_empty() => {
                let _ = writeln!(out, "{}: nothing to merge", system.system);
            }
            None => {
                let _ = writeln!(out, "{}:", system.system);
            }
        }
        for outcome in &system.outcomes {
            let _ = writeln!(out, "  {} {}", verb(outcome.kind), outcome.title);
            for note in &outcome.notes {
                let _ = writeln!(out, "    {note}");
            }
            if report.dry_run || outcome.kind == Kind::PutBack {
                for step in &outcome.steps {
                    let _ = writeln!(out, "    - {step}");
                }
            }
        }
    }
    if report.interrupted {
        let _ = writeln!(
            out,
            "interrupted: the sets not reached are left as they were"
        );
    }
    out
}
