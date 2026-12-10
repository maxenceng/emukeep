//! The checks of `apply`, `launch` and `pads`: each target's installs, the translations its
//! entries need, and whether it runs.

use super::{Check, Machine, Status, Usage, translations};
use crate::adapters::{Adapter, Install, InstallKind, RunState};
use crate::intent::Intent;

pub(super) fn usage(machine: &Machine<'_>, intent: &Intent) -> Usage {
    if intent.targets().is_empty() {
        return Usage::NotUsed;
    }
    let mut checks = Vec::new();
    for (name, target) in intent.targets() {
        let Some(adapter) = machine.adapters.adapter(name, target) else {
            checks.push(
                Check::new(
                    format!("adapter of {name}"),
                    Status::Missing,
                    format!("emukeep has no adapter for `{name}` yet"),
                )
                .fix(format!(
                    "remove emulators/{name}.toml, or declare its files in [paths]"
                )),
            );
            continue;
        };
        let installs = adapter.installs();
        checks.push(installs_check(name, adapter.as_ref(), &installs));
        checks.extend(translations::check(
            name,
            adapter.as_ref(),
            &installs,
            intent,
        ));
        checks.push(run_state_check(name, adapter.as_ref(), machine));
    }
    Usage::Used(checks)
}

fn installs_check(name: &str, adapter: &dyn Adapter, installs: &[Install]) -> Check {
    let check = format!("install of {name}");
    if installs.is_empty() {
        return Check::new(check, Status::Missing, "no install was found").fix(format!(
            "install {name}, or start it once so it writes its config"
        ));
    }
    let found: Vec<String> = installs
        .iter()
        .map(|install| {
            let version = match (&install.version, adapter.version_scheme()) {
                (Some(version), Some(scheme)) => format!("version {}", scheme.format(version)),
                _ => "version unknown".to_owned(),
            };
            format!("{}, {version}", kind_name(install.kind))
        })
        .collect();
    Check::new(check, Status::Ready, found.join("; "))
}

/// `apply` never writes a running target's files, which it would overwrite on exit.
fn run_state_check(name: &str, adapter: &dyn Adapter, machine: &Machine<'_>) -> Check {
    let check = format!("{name} not running");
    match adapter.is_running(machine.processes) {
        RunState::NotRunning => Check::new(check, Status::Ready, format!("{name} is not running")),
        RunState::Running => Check::new(check, Status::Warning, format!("{name} is running")).fix(
            format!("close {name} before apply, which never writes a running target"),
        ),
        RunState::Undeclared => Check::new(
            check,
            Status::Warning,
            format!("no process is declared for {name}, so whether it runs is not known"),
        )
        .fix(format!(
            "declare its [process] name or flatpak app id in emulators/{name}.toml"
        )),
        RunState::CannotList => Check::new(
            check,
            Status::Warning,
            "the running processes could not be listed, so whether it runs is not known",
        )
        .fix(format!("make sure {name} is closed before apply")),
    }
}

fn kind_name(kind: InstallKind) -> &'static str {
    match kind {
        InstallKind::Declared => "declared",
        InstallKind::AppImage => "AppImage",
        InstallKind::Flatpak => "Flatpak",
        InstallKind::Native => "native",
        InstallKind::Portable => "portable",
    }
}
