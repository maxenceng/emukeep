use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Merged,
    Extended,
    Uncertain,
    Skipped,
    Repaired,
    Warning,
    PutBack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub kind: Kind,
    pub title: String,
    pub notes: Vec<String>,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemReport {
    pub system: String,
    pub skipped: Option<String>,
    pub outcomes: Vec<Outcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub refusal: Option<String>,
    pub dry_run: bool,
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

    pub fn succeeded(&self) -> bool {
        self.refusal.is_none()
            && !self.interrupted
            && !self
                .systems
                .iter()
                .flat_map(|system| &system.outcomes)
                .any(|outcome| outcome.kind == Kind::PutBack)
    }

    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Outcome> {
        self.systems
            .iter()
            .flat_map(|system| &system.outcomes)
            .filter(move |outcome| outcome.kind == kind)
    }
}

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
