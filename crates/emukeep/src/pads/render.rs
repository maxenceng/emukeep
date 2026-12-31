//! The report as text.

use std::fmt::Write as _;

use emukeep_core::controllers::{Unknown, Verdict};

use super::model::{Change, InstallReport, Line, Listing, Report, TargetState};

/// The report as text for a person.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    for target in &report.targets {
        let _ = writeln!(out, "{}", target.name);
        for note in &target.notes {
            let _ = writeln!(out, "  note: {note}");
        }
        match &target.state {
            TargetState::NotChecked(why) => {
                let _ = writeln!(out, "  not checked: {why}");
            }
            TargetState::Skipped(why) => {
                let _ = writeln!(out, "  skipped: {why}");
            }
            TargetState::Refused(why) => {
                let _ = writeln!(out, "  refused: {why}");
            }
            TargetState::Installs(installs) => {
                for install in installs {
                    install_text(&mut out, install);
                }
            }
        }
    }
    out
}

fn install_text(out: &mut String, install: &InstallReport) {
    let _ = writeln!(out, "  {}", install.label);
    if let Some(listing) = &install.listing {
        listing_text(out, listing);
    }
    if let Some(why) = &install.not_listed {
        let _ = writeln!(out, "    pads not listed: {why}");
    }
    for (file, why) in &install.unreadable {
        let _ = writeln!(out, "    unreadable  {}: {why}", file.display());
    }
    if install.lines.is_empty() && install.unreadable.is_empty() {
        let _ = writeln!(out, "    no pad bindings");
    }
    for line in &install.lines {
        line_text(out, line);
    }
}

fn listing_text(out: &mut String, listing: &Listing) {
    let _ = writeln!(out, "    pads listed with {}", listing.library);
    let pads = if listing.pads.is_empty() {
        "none connected".to_owned()
    } else {
        listing.pads.join(", ")
    };
    let _ = writeln!(out, "    connected: {pads}");
    let pairs = |pairs: &[(String, String)]| {
        pairs
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    if !listing.hints.is_empty() {
        let _ = writeln!(out, "    hints: {}", pairs(&listing.hints));
    }
    if !listing.env.is_empty() {
        let _ = writeln!(out, "    environment: {}", pairs(&listing.env));
    }
    if listing.host_copy {
        let _ = writeln!(
            out,
            "    warning: the host's libSDL3 listed them and not the emulator's own, so they may not be what it sees"
        );
        for failed in &listing.own_failed {
            let _ = writeln!(out, "      its own copy did not answer: {failed}");
        }
    }
    if listing.sdl2 {
        let _ = writeln!(
            out,
            "    warning: the emulator reads input through SDL2, which these pads were not listed with: the ids it writes may differ from the ones shown"
        );
    }
}

fn line_text(out: &mut String, line: &Line) {
    let slot = line.binding.slot.map_or_else(
        || "saved profile".to_owned(),
        |slot| {
            let unplugged = if line.binding.unplugged {
                ", unplugged"
            } else {
                ""
            };
            format!("player {}{unplugged}", slot + 1)
        },
    );
    let place = format!(
        "{} {} ({slot})",
        line.binding.file.display(),
        line.binding.place
    );
    let (state, detail) = describe(line);
    let _ = writeln!(out, "    {state:<8}  {place}: {detail}");
}

/// The state word of a line and what it adds.
fn describe(line: &Line) -> (&'static str, String) {
    let held = if line.binding.written.is_empty() {
        "a pad position".to_owned()
    } else {
        line.binding.written.clone()
    };
    let to = line
        .target
        .as_ref()
        .map(|target| format!("{} ({})", target.id, target.pads.join(" + ")));
    match &line.verdict {
        None => (
            "unknown",
            format!("{held}: not checked, as no pads were listed"),
        ),
        Some(Verdict::Ok) => ("ok", held),
        Some(Verdict::Drifted { .. }) => (
            if line.change == Change::Done {
                "fixed"
            } else {
                "drifted"
            },
            format!(
                "{held} is now {}{}",
                to.unwrap_or_else(|| "an id this install cannot write".to_owned()),
                change_text(&line.change)
            ),
        ),
        Some(Verdict::Stale { family, .. }) => {
            let family = family.as_ref().map_or_else(
                || "a pad of no known family".to_owned(),
                |f| format!("{f:?}"),
            );
            let point = match (&to, &line.change) {
                (Some(to), Change::NeedsYes) => format!(" (--yes would point it at {to})"),
                (Some(to), Change::Done) => format!(" (pointed at {to})"),
                (Some(to), _) => format!(" (could be pointed at {to})"),
                (None, _) => " (no connected pad of its family in its slot)".to_owned(),
            };
            (
                if line.change == Change::Done {
                    "repointed"
                } else {
                    "stale"
                },
                format!(
                    "{held} names no connected pad; it is {family}{point}{}",
                    change_refusal(&line.change)
                ),
            )
        }
        Some(Verdict::Unknown(unknown)) => (
            "unknown",
            format!(
                "{held}: {}",
                match unknown {
                    Unknown::PadConnected => "a pad is connected there".to_owned(),
                    Unknown::NoPadThere => "no pad is connected there".to_owned(),
                    Unknown::Unreadable(why) => format!("not checked: {why}"),
                }
            ),
        ),
    }
}

fn change_text(change: &Change) -> String {
    match change {
        Change::Done => " (rewritten)".to_owned(),
        other => change_refusal(other),
    }
}

fn change_refusal(change: &Change) -> String {
    match change {
        Change::Refused(why) => format!(" -- refused: {why}"),
        Change::Failed(why) => format!(" -- failed: {why}"),
        _ => String::new(),
    }
}
