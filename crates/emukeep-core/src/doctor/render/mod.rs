//! The report as a person reads it, and as `--json` writes it.
//!
//! The intent dir check comes first, on its own: every feature needs it, so it sits under none.

use std::fmt::Write as _;

use super::{Check, Report, Status, Usage};

/// The version of the `--json` layout. Raised when a field changes meaning or goes away.
pub const SCHEMA_VERSION: u32 = 1;

/// One check as `doctor` prints it, and as a command prints a check that stops it or warns.
pub fn check_text(check: &Check) -> String {
    const INDENT: &str = "         ";
    let mut out = format!(
        "{:<9}{}: {}\n",
        status_name(check.status),
        check.name,
        check.detail
    );
    for message in &check.messages {
        let _ = writeln!(out, "{INDENT}{message}");
    }
    if let Some(fix) = &check.fix {
        let _ = writeln!(out, "{INDENT}fix: {fix}");
    }
    out
}

/// The whole report, per feature, then whether every used feature is ready.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    let section = |out: &mut String, heading: &str, checks: &[Check]| {
        let _ = writeln!(out, "{heading}");
        for check in checks {
            for line in check_text(check).lines() {
                let _ = writeln!(out, "  {line}");
            }
        }
    };
    section(&mut out, "intent", std::slice::from_ref(report.intent()));
    for (feature, usage) in report.features() {
        let checks = match usage {
            Usage::Used(checks) => checks.as_slice(),
            Usage::NotUsed | Usage::NotKnown => &[],
        };
        section(&mut out, feature.label(), checks);
        match usage {
            Usage::Used(_) => {}
            Usage::NotUsed => out.push_str("  not used\n"),
            Usage::NotKnown => out.push_str("  not checked: the intent did not load\n"),
        }
    }
    let (missing, warnings) = counts(report);
    let warnings = match warnings {
        0 => String::new(),
        1 => "1 warning".to_owned(),
        n => format!("{n} warnings"),
    };
    let summary = match (missing, warnings.is_empty()) {
        (0, true) => "ready".to_owned(),
        (0, false) => format!("ready, {warnings}"),
        (n, empty) => {
            let missing = if n == 1 {
                "1 check missing".to_owned()
            } else {
                format!("{n} checks missing")
            };
            if empty {
                format!("not ready: {missing}")
            } else {
                format!("not ready: {missing}, {warnings}")
            }
        }
    };
    let _ = writeln!(out, "\n{summary}");
    out
}

/// The whole report as one line of JSON.
pub fn json(report: &Report) -> String {
    let features: Vec<String> = report
        .features()
        .iter()
        .map(|(feature, usage)| {
            let (usage, checks) = match usage {
                Usage::Used(checks) => ("used", checks.as_slice()),
                Usage::NotUsed => ("not-used", &[][..]),
                Usage::NotKnown => ("not-known", &[][..]),
            };
            let checks: Vec<String> = checks.iter().map(check_json).collect();
            format!(
                r#"{{"feature":{},"label":{},"usage":{},"checks":[{}]}}"#,
                string(feature.id()),
                string(feature.label()),
                string(usage),
                checks.join(",")
            )
        })
        .collect();
    format!(
        "{{\"schema_version\":{SCHEMA_VERSION},\"ready\":{},\"intent\":{},\"features\":[{}]}}\n",
        report.is_ready(),
        check_json(report.intent()),
        features.join(",")
    )
}

/// Missing checks and warnings, of the intent and of the features the intent uses. A check
/// listed under several features counts once.
fn counts(report: &Report) -> (usize, usize) {
    let used = report.features().iter().flat_map(|(_, usage)| match usage {
        Usage::Used(checks) => checks.as_slice(),
        Usage::NotUsed | Usage::NotKnown => &[],
    });
    let mut all: Vec<&Check> = Vec::new();
    for check in std::iter::once(report.intent()).chain(used) {
        if !all.contains(&check) {
            all.push(check);
        }
    }
    let count = |status| all.iter().filter(|c| c.status == status).count();
    (count(Status::Missing), count(Status::Warning))
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Ready => "ready",
        Status::Warning => "warning",
        Status::Missing => "missing",
    }
}

fn check_json(check: &Check) -> String {
    let messages: Vec<String> = check.messages.iter().map(|m| string(m)).collect();
    format!(
        r#"{{"name":{},"target":{},"status":{},"detail":{},"messages":[{}],"fix":{}}}"#,
        string(&check.name),
        optional(check.target.as_deref()),
        string(status_name(check.status)),
        string(&check.detail),
        messages.join(","),
        optional(check.fix.as_deref())
    )
}

/// `text` as a JSON string, or `null`.
fn optional(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), string)
}

/// `text` as a JSON string.
fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests;
