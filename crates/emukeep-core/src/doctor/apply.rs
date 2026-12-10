//! The checks of `apply`, `launch` and `pads`: each target's installs, the files its entries
//! write, the translations they need, and whether it runs.

use std::collections::BTreeSet;
use std::path::Path;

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
                ))
                .of(name),
            );
            continue;
        };
        let installs = adapter.installs();
        let target_checks = [
            Some(installs_check(name, adapter.as_ref(), &installs)),
            files_check(name, &installs, intent),
            translations::check(name, adapter.as_ref(), &installs, intent),
            Some(run_state_check(name, adapter.as_ref(), machine)),
        ];
        checks.extend(target_checks.into_iter().flatten().map(|c| c.of(name)));
    }
    Usage::Used(checks)
}

/// Every file the target's entries write, in every install, is where `apply` will open it; `None`
/// when no entry writes to the target. A declared install is found from the intent alone, so
/// this is what tells it is really there.
fn files_check(name: &str, installs: &[Install], intent: &Intent) -> Option<Check> {
    let files: BTreeSet<&str> = intent
        .entries()
        .iter()
        .filter(|entry| entry.target == name)
        .map(|entry| entry.key.file.as_str())
        .collect();
    if files.is_empty() || installs.is_empty() {
        return None;
    }
    let check = format!("files of {name}");
    let mut gaps = Vec::new();
    for install in installs {
        for file in &files {
            let gap = match install.files.get(*file) {
                None => format!("emukeep does not know where {file} is"),
                Some(path) if !path.is_absolute() => format!(
                    "{file} is at {}, which is relative: a `~` path needs HOME",
                    path.display()
                ),
                Some(path) if !Path::new(path).is_file() => {
                    format!("{file} is not at {}", path.display())
                }
                Some(_) => continue,
            };
            if !gaps.contains(&gap) {
                gaps.push(gap);
            }
        }
    }
    Some(if gaps.is_empty() {
        Check::new(check, Status::Ready, format!("{} found", files.len()))
    } else {
        Check::new(check, Status::Missing, gaps.join("; ")).fix(format!(
            "start {name} once so it writes its config, or correct the path in emulators/{name}.toml"
        ))
    })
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
