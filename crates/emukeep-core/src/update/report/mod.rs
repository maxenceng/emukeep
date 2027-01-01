use std::fmt::Write as _;

use super::judge::Class;
use crate::intent::{NativeEntry, NativeKey, Setting, Value};
use crate::json::{optional, string};

#[cfg(test)]
mod tests;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Intact,
    Affected,
    Inconclusive(String),
    Refused(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    pub entry: NativeEntry,
    pub game: Option<String>,
    pub class: Class,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub file: String,
    pub key: NativeKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Builds {
    pub installed: Option<String>,
    pub candidate: Option<String>,
    pub source: String,
    pub installed_commit: Option<String>,
    pub candidate_commit: Option<String>,
}

impl Builds {
    pub fn new(installed: &str, candidate: &str, source: &str) -> Self {
        Self {
            installed: Some(installed.to_owned()),
            candidate: Some(candidate.to_owned()),
            source: source.to_owned(),
            installed_commit: None,
            candidate_commit: None,
        }
    }

    #[must_use]
    pub fn commits(mut self, installed: &str, candidate: &str) -> Self {
        self.installed_commit = Some(installed.to_owned());
        self.candidate_commit = Some(candidate.to_owned());
        self
    }
}

fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub target: String,
    pub builds: Builds,
    pub verdict: Verdict,
    pub entries: Vec<Judged>,
    pub added: Vec<Added>,
    pub notes: Vec<String>,
}

impl Report {
    pub fn judged(target: &str, builds: Builds, entries: Vec<Judged>) -> Self {
        let verdict = if entries.iter().all(|judged| judged.class.holds()) {
            Verdict::Intact
        } else {
            Verdict::Affected
        };
        Self {
            target: target.to_owned(),
            builds,
            verdict,
            entries,
            added: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn inconclusive(target: &str, why: impl Into<String>) -> Self {
        Self::ended(target, Verdict::Inconclusive(why.into()))
    }

    pub fn refused(target: &str, why: impl Into<String>) -> Self {
        Self::ended(target, Verdict::Refused(why.into()))
    }

    fn ended(target: &str, verdict: Verdict) -> Self {
        Self {
            target: target.to_owned(),
            builds: Builds::default(),
            verdict,
            entries: Vec::new(),
            added: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[must_use]
    pub fn about(mut self, builds: Builds) -> Self {
        self.builds = builds;
        self
    }

    #[must_use]
    pub fn noting(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn exit_code(&self) -> u8 {
        match self.verdict {
            Verdict::Intact => 0,
            Verdict::Affected => 1,
            Verdict::Inconclusive(_) => 2,
            Verdict::Refused(_) => 3,
        }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "check-update {}: {}", self.target, self.headline());
        if let Some(line) = self.builds_line() {
            let _ = writeln!(out, "  {line}");
        }
        if !self.builds.source.is_empty() {
            let _ = writeln!(out, "  candidate: {}", self.builds.source);
        }
        for judged in &self.entries {
            out.push_str(&entry_text(judged));
        }
        if !self.added.is_empty() {
            let _ = writeln!(out, "  keys the candidate added (for information only):");
            for added in &self.added {
                let _ = writeln!(out, "    {}", key_text(&added.file, &added.key));
            }
        }
        for note in &self.notes {
            let _ = writeln!(out, "  note: {note}");
        }
        out
    }

    fn headline(&self) -> String {
        match &self.verdict {
            Verdict::Intact => format!(
                "intact: every one of {} entries was kept",
                self.entries.len()
            ),
            Verdict::Affected => {
                let lost = self
                    .entries
                    .iter()
                    .filter(|judged| !judged.class.holds())
                    .count();
                format!(
                    "affected: {lost} of {} entries did not survive",
                    self.entries.len()
                )
            }
            Verdict::Inconclusive(why) => format!("inconclusive: {why}"),
            Verdict::Refused(why) => format!("refused: {why}"),
        }
    }

    fn builds_line(&self) -> Option<String> {
        match (&self.builds.installed, &self.builds.candidate) {
            (None, None) => None,
            (installed, candidate) => {
                let named = |version: &Option<String>, commit: &Option<String>| {
                    let version = version.as_deref().unwrap_or("of an unknown version");
                    match commit {
                        Some(commit) => format!("{version} (commit {})", short(commit)),
                        None => version.to_owned(),
                    }
                };
                Some(format!(
                    "installed {}, candidate {}",
                    named(installed, &self.builds.installed_commit),
                    named(candidate, &self.builds.candidate_commit)
                ))
            }
        }
    }

    pub fn json(&self) -> String {
        let (verdict, reason) = match &self.verdict {
            Verdict::Intact => ("intact", None),
            Verdict::Affected => ("affected", None),
            Verdict::Inconclusive(why) => ("inconclusive", Some(why.as_str())),
            Verdict::Refused(why) => ("refused", Some(why.as_str())),
        };
        let mut out = String::new();
        let _ = writeln!(out, "{{");
        let _ = writeln!(out, "  \"schema_version\": {SCHEMA_VERSION},");
        let _ = writeln!(out, "  \"target\": {},", string(&self.target));
        let _ = writeln!(out, "  \"verdict\": {},", string(verdict));
        let _ = writeln!(out, "  \"reason\": {},", optional(reason));
        let _ = writeln!(out, "  \"exit_code\": {},", self.exit_code());
        let _ = writeln!(
            out,
            "  \"installed\": {},",
            optional(self.builds.installed.as_deref())
        );
        let _ = writeln!(
            out,
            "  \"candidate\": {},",
            optional(self.builds.candidate.as_deref())
        );
        let _ = writeln!(
            out,
            "  \"installed_commit\": {},",
            optional(self.builds.installed_commit.as_deref())
        );
        let _ = writeln!(
            out,
            "  \"candidate_commit\": {},",
            optional(self.builds.candidate_commit.as_deref())
        );
        let _ = writeln!(out, "  \"source\": {},", string(&self.builds.source));
        let entries: Vec<String> = self.entries.iter().map(entry_json).collect();
        let _ = writeln!(out, "  \"entries\": [{}],", list(&entries));
        let added: Vec<String> = self
            .added
            .iter()
            .map(|added| key_json(&added.file, &added.key))
            .collect();
        let _ = writeln!(out, "  \"added\": [{}],", list(&added));
        let notes: Vec<String> = self.notes.iter().map(|note| string(note)).collect();
        let _ = writeln!(out, "  \"notes\": [{}]", list(&notes));
        let _ = writeln!(out, "}}");
        out
    }
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        String::new()
    } else {
        format!("\n    {}\n  ", items.join(",\n    "))
    }
}

fn key_text(file: &str, key: &NativeKey) -> String {
    NativeKey::new(file, key.section.as_deref(), &key.key).to_string()
}

fn key_json(file: &str, key: &NativeKey) -> String {
    format!(
        "{{ \"file\": {}, \"section\": {}, \"key\": {} }}",
        string(file),
        optional(key.section.as_deref()),
        string(&key.key)
    )
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        Value::Integer(n) => n.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Boolean(b) => b.to_string(),
    }
}

fn setting_text(setting: &Setting) -> String {
    match setting {
        Setting::Set(value) => format!("= {}", value_text(value)),
        Setting::Unset => "unset".to_owned(),
    }
}

fn class_name(class: &Class) -> &'static str {
    match class {
        Class::Kept => "kept",
        Class::Renamed { .. } => "renamed",
        Class::Dropped => "dropped",
        Class::Reset { .. } => "reset",
        Class::MeaningChanged { .. } => "meaning-changed",
    }
}

fn entry_text(judged: &Judged) -> String {
    let entry = &judged.entry;
    let game = judged
        .game
        .as_ref()
        .map_or_else(String::new, |id| format!(" (game {id})"));
    let said = match &judged.class {
        Class::Kept => String::new(),
        Class::Renamed { to } => {
            format!(": the candidate reads it as `{to}`: rename it in the intent")
        }
        Class::Dropped => ": the candidate no longer holds it".to_owned(),
        Class::Reset { now: Some(now) } => {
            format!(": it holds another value, now {}", value_text(now))
        }
        Class::Reset { now: None } => ": it holds another value".to_owned(),
        Class::MeaningChanged {
            was,
            now: Some(now),
        } => {
            format!(
                ": the stored value is the same, but the candidate calls it `{now}` where `{was}` was meant"
            )
        }
        Class::MeaningChanged { was, now: None } => {
            format!(
                ": the stored value is the same, but the candidate has no name for it, where `{was}` was meant"
            )
        }
    };
    format!(
        "  {:<16}{}{game} {}{said}  [{}]\n",
        class_name(&judged.class),
        entry.key,
        setting_text(&entry.setting),
        entry.at
    )
}

fn entry_json(judged: &Judged) -> String {
    let entry = &judged.entry;
    let hint = match &judged.class {
        Class::Renamed { to } => Some(to.clone()),
        Class::MeaningChanged { now, .. } => now.clone(),
        _ => None,
    };
    let now = match &judged.class {
        Class::Reset { now: Some(now) } => Some(value_text(now)),
        _ => None,
    };
    format!(
        "{{ \"key\": {}, \"game\": {}, \"class\": {}, \"hint\": {}, \"now\": {}, \"at\": {} }}",
        key_json(&entry.key.file, &entry.key),
        optional(judged.game.as_deref()),
        string(class_name(&judged.class)),
        optional(hint.as_deref()),
        optional(now.as_deref()),
        string(&entry.at.to_string())
    )
}
