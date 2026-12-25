//! The prune report as a person reads it, and as `--json` writes it.

use std::fmt::Write as _;

use super::outcome::{FileOutcome, Report, Whole};
use crate::apply::Status;
use crate::json::{optional, string};

/// The version of the `--json` layout.
pub const SCHEMA_VERSION: u32 = 1;

/// One line per target, then each file with what was found in it, then the folder of the backups.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    if !report.apply {
        out.push_str("dry run, nothing is written: run again with --apply to change the files\n");
    }
    for target in &report.targets {
        let head = format!(
            "{:<10} {}",
            status_label(target.status, report.apply),
            target.target
        );
        match &target.reason {
            Some(reason) => {
                let _ = writeln!(out, "{head}: {reason}");
            }
            None => {
                let _ = writeln!(out, "{head}");
            }
        }
        for warning in &target.warnings {
            let _ = writeln!(out, "           warning: {warning}");
        }
        for file in &target.files {
            file_text(&mut out, file, report.apply);
        }
    }
    if let Some(folder) = &report.backups {
        let _ = writeln!(out, "\nbacked up to {}", folder.display());
    }
    out
}

fn status_label(status: Status, apply: bool) -> &'static str {
    match status {
        Status::Written if apply => "pruned",
        Status::Written => "would prune",
        Status::Unchanged => "nothing",
        Status::Skipped => "skipped",
        Status::Refused => "refused",
        Status::Failed => "failed",
    }
}

fn file_text(out: &mut String, file: &FileOutcome, apply: bool) {
    let verb = if apply { "removed" } else { "would remove" };
    let _ = writeln!(out, "  {} (game {})", file.path.display(), file.game);
    for redundant in &file.redundant {
        let _ = writeln!(
            out,
            "    {verb} {}: redundant, the emulator reads {:?} without it",
            redundant.key, redundant.value
        );
    }
    for missing in &file.missing {
        if missing.pinned {
            let _ = writeln!(
                out,
                "    kept {}: names the profile `{}`, which is not in {}, but the intent sets it (pinned)",
                missing.key,
                missing.profile,
                missing.looked_in.display()
            );
        } else {
            let _ = writeln!(
                out,
                "    {verb} {}: names the profile `{}`, which is not in {}",
                missing.key,
                missing.profile,
                missing.looked_in.display()
            );
        }
    }
    match &file.whole {
        Some(Whole::Same { as_file }) => {
            let _ = writeln!(
                out,
                "    {} the file: it holds what {} holds",
                if apply { "deleted" } else { "would delete" },
                as_file.display()
            );
        }
        Some(Whole::Kept(reason)) => {
            let _ = writeln!(out, "    kept whole: {reason}");
        }
        None if file.deleted => {
            let _ = writeln!(
                out,
                "    {} the file: nothing is left in it",
                if apply { "deleted" } else { "would delete" }
            );
        }
        None => {}
    }
    if let Some(reason) = &file.kept {
        let _ = writeln!(out, "    kept the file, with nothing left in it: {reason}");
    }
}

/// The whole report as one line of JSON.
pub fn json(report: &Report) -> String {
    let targets: Vec<String> = report.targets.iter().map(target_json).collect();
    format!(
        "{{\"schema_version\":{SCHEMA_VERSION},\"apply\":{},\"succeeded\":{},\"backups\":{},\"targets\":[{}]}}\n",
        report.apply,
        report.succeeded(),
        optional(
            report
                .backups
                .as_ref()
                .map(|path| path.display().to_string())
                .as_deref()
        ),
        targets.join(",")
    )
}

fn target_json(target: &super::outcome::TargetOutcome) -> String {
    let files: Vec<String> = target.files.iter().map(file_json).collect();
    let warnings: Vec<String> = target.warnings.iter().map(|w| string(w)).collect();
    format!(
        "{{\"target\":{},\"status\":{},\"reason\":{},\"warnings\":[{}],\"files\":[{}]}}",
        string(&target.target),
        string(status_name(target.status)),
        optional(target.reason.as_deref()),
        warnings.join(","),
        files.join(",")
    )
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Written => "pruned",
        Status::Unchanged => "nothing",
        Status::Skipped => "skipped",
        Status::Refused => "refused",
        Status::Failed => "failed",
    }
}

fn file_json(file: &FileOutcome) -> String {
    let redundant: Vec<String> = file
        .redundant
        .iter()
        .map(|r| format!("{{\"key\":{}}}", string(&r.key.to_string())))
        .collect();
    let missing: Vec<String> = file
        .missing
        .iter()
        .map(|m| {
            format!(
                "{{\"key\":{},\"profile\":{},\"pinned\":{}}}",
                string(&m.key.to_string()),
                string(&m.profile),
                m.pinned
            )
        })
        .collect();
    let whole = match &file.whole {
        Some(Whole::Same { .. }) => "\"same\"",
        Some(Whole::Kept(_)) => "\"kept\"",
        None => "null",
    };
    format!(
        "{{\"path\":{},\"game\":{},\"redundant\":[{}],\"missing\":[{}],\"whole\":{whole},\"deleted\":{}}}",
        string(&file.path.display().to_string()),
        string(&file.game),
        redundant.join(","),
        missing.join(","),
        file.deleted
    )
}
