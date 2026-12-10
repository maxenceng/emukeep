//! The report as a person reads it, and as `--json` writes it.
//!
//! The intent dir check is printed first under `apply / launch / pads`, the feature that reads
//! the intent most, so every check sits under one feature.

use std::fmt::Write as _;

use super::{Check, Feature, Report, Status, Usage};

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
    for (feature, checks, usage) in groups(report) {
        let _ = writeln!(out, "{}", feature.label());
        for check in checks {
            for line in check_text(check).lines() {
                let _ = writeln!(out, "  {line}");
            }
        }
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
    let features: Vec<String> = groups(report)
        .into_iter()
        .map(|(feature, checks, usage)| {
            let usage = match usage {
                Usage::Used(_) => "used",
                Usage::NotUsed => "not-used",
                Usage::NotKnown => "not-known",
            };
            let checks: Vec<String> = checks.into_iter().map(check_json).collect();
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
        "{{\"schema_version\":{SCHEMA_VERSION},\"ready\":{},\"features\":[{}]}}\n",
        report.passes(),
        features.join(",")
    )
}

/// Each feature with the checks printed under it.
fn groups(report: &Report) -> Vec<(Feature, Vec<&Check>, &Usage)> {
    report
        .features()
        .iter()
        .map(|(feature, usage)| {
            let mut checks = Vec::new();
            if *feature == Feature::Apply {
                checks.push(report.intent());
            }
            if let Usage::Used(own) = usage {
                checks.extend(own);
            }
            (*feature, checks, usage)
        })
        .collect()
}

/// Missing checks and warnings, of the intent and of the features the intent uses.
fn counts(report: &Report) -> (usize, usize) {
    let used = report.features().iter().flat_map(|(_, usage)| match usage {
        Usage::Used(checks) => checks.as_slice(),
        Usage::NotUsed | Usage::NotKnown => &[],
    });
    let all: Vec<&Check> = std::iter::once(report.intent()).chain(used).collect();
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
        r#"{{"name":{},"status":{},"detail":{},"messages":[{}],"fix":{}}}"#,
        string(&check.name),
        string(status_name(check.status)),
        string(&check.detail),
        messages.join(","),
        check
            .fix
            .as_deref()
            .map_or_else(|| "null".to_owned(), string)
    )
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
