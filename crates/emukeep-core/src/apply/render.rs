use std::fmt::Write as _;

use super::{Change, Report, Status, TargetOutcome};
use crate::json::{optional, string};

pub const SCHEMA_VERSION: u32 = 1;

pub fn text(report: &Report) -> String {
    let width = if report.dry_run { 13 } else { 11 };
    let indent = " ".repeat(width);
    let mut out = String::new();
    if report.dry_run {
        out.push_str("dry run, nothing is written\n");
    }
    if let Some(display) = &report.display {
        let _ = writeln!(
            out,
            "display profile `{}`: {}",
            display.profile, display.why
        );
    }
    for target in &report.targets {
        let head = format!(
            "{:<width$}{}",
            status_label(target.status, report.dry_run),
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
            let _ = writeln!(out, "{indent}warning: {warning}");
        }
        for change in &target.changes {
            let _ = writeln!(out, "{indent}{}", change_text(change, report.dry_run));
        }
    }
    let _ = writeln!(out, "\n{}", counts(report));
    out
}

pub fn json(report: &Report) -> String {
    let targets: Vec<String> = report.targets.iter().map(target_json).collect();
    let display = report.display.as_ref().map_or_else(
        || "null".to_owned(),
        |display| {
            format!(
                r#"{{"profile":{},"why":{}}}"#,
                string(&display.profile),
                string(&display.why)
            )
        },
    );
    format!(
        "{{\"schema_version\":{SCHEMA_VERSION},\"dry_run\":{},\"succeeded\":{},\"display\":{display},\"targets\":[{}]}}\n",
        report.dry_run,
        report.succeeded(),
        targets.join(",")
    )
}

fn status_label(status: Status, dry_run: bool) -> &'static str {
    match status {
        Status::Written if dry_run => "would write",
        Status::Written => "written",
        Status::Unchanged => "unchanged",
        Status::Skipped => "skipped",
        Status::Refused => "refused",
        Status::Failed => "failed",
    }
}

fn status_id(status: Status) -> &'static str {
    match status {
        Status::Written => "written",
        Status::Unchanged => "unchanged",
        Status::Skipped => "skipped",
        Status::Refused => "refused",
        Status::Failed => "failed",
    }
}

fn change_text(change: &Change, dry_run: bool) -> String {
    match change {
        Change::FirstRun { path } if dry_run => {
            format!("would start it once to create {}", path.display())
        }
        Change::FirstRun { path } => format!("started it once to create {}", path.display()),
        Change::Keys { path, keys } => format!("{}: {}", path.display(), keys.join(", ")),
        Change::Placed { path } => format!("placed {}", path.display()),
        Change::Layout { path } => format!("layout written to {}", path.display()),
        Change::Enabled { game, name } => format!("enabled `{name}` for game {game}"),
        Change::Unplugged {
            player,
            system,
            game,
        } => {
            let done = if dry_run { "would unplug" } else { "unplugged" };
            let game = game
                .as_ref()
                .map_or_else(String::new, |game| format!(" for game {game}"));
            format!("{done} player {player} ({system}){game}")
        }
        Change::LayoutRemoved {
            player,
            system,
            game,
        } => {
            let done = if dry_run { "would remove" } else { "removed" };
            format!("{done} the layout of player {player} ({system}) for game {game}")
        }
        Change::EnabledGlobally { name } => format!("enabled `{name}`"),
    }
}

fn counts(report: &Report) -> String {
    let count = |status| report.targets.iter().filter(|t| t.status == status).count();
    let written = if report.dry_run {
        "would be written"
    } else {
        "written"
    };
    format!(
        "{} {written}, {} unchanged, {} skipped, {} refused, {} failed",
        count(Status::Written),
        count(Status::Unchanged),
        count(Status::Skipped),
        count(Status::Refused),
        count(Status::Failed)
    )
}

fn target_json(target: &TargetOutcome) -> String {
    let warnings: Vec<String> = target.warnings.iter().map(|w| string(w)).collect();
    let changes: Vec<String> = target.changes.iter().map(change_json).collect();
    format!(
        r#"{{"target":{},"status":{},"reason":{},"warnings":[{}],"changes":[{}]}}"#,
        string(&target.target),
        string(status_id(target.status)),
        optional(target.reason.as_deref()),
        warnings.join(","),
        changes.join(",")
    )
}

fn change_json(change: &Change) -> String {
    match change {
        Change::Keys { path, keys } => {
            let keys: Vec<String> = keys.iter().map(|k| string(k)).collect();
            format!(
                r#"{{"kind":"keys","path":{},"keys":[{}]}}"#,
                string(&path.display().to_string()),
                keys.join(",")
            )
        }
        Change::FirstRun { path } => format!(
            r#"{{"kind":"first_run","path":{}}}"#,
            string(&path.display().to_string())
        ),
        Change::Placed { path } => format!(
            r#"{{"kind":"placed","path":{}}}"#,
            string(&path.display().to_string())
        ),
        Change::Layout { path } => format!(
            r#"{{"kind":"layout","path":{}}}"#,
            string(&path.display().to_string())
        ),
        Change::Enabled { game, name } => format!(
            r#"{{"kind":"enabled","game":{},"name":{}}}"#,
            string(game),
            string(name)
        ),
        Change::Unplugged {
            player,
            system,
            game,
        } => format!(
            r#"{{"kind":"unplugged","player":{player},"system":{},"game":{}}}"#,
            string(system),
            optional(game.as_deref())
        ),
        Change::LayoutRemoved {
            player,
            system,
            game,
        } => format!(
            r#"{{"kind":"layout_removed","player":{player},"system":{},"game":{}}}"#,
            string(system),
            string(game)
        ),
        Change::EnabledGlobally { name } => {
            format!(r#"{{"kind":"enabled","name":{}}}"#, string(name))
        }
    }
}
