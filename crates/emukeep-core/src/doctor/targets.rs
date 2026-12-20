//! The checks of each target the intent names: its installs, the files its entries write, the
//! translations they need, and whether it runs. `apply`, `launch` and `pads` all write the
//! targets' configs, so each of them lists these.

use std::collections::BTreeSet;
use std::path::Path;

use super::{Check, Machine, Status, translations};
use crate::adapters::{Adapter, AdapterError, Install, InstallKind, RunState};
use crate::intent::{Intent, Scope};

/// The checks of every target; `None` when the intent names no target.
pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Option<Vec<Check>> {
    if intent.targets().is_empty() {
        return None;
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
            files_check(name, adapter.as_ref(), &installs, intent),
            translations::check(name, adapter.as_ref(), &installs, intent),
            other_config_check(name, adapter.as_ref(), &installs),
            Some(run_state_check(name, adapter.as_ref(), machine)),
        ];
        checks.extend(target_checks.into_iter().flatten().map(|c| c.of(name)));
    }
    Some(checks)
}

/// Every file the target's entries write, in every install (but a game's own), is where `apply` will open it; `None`
/// when no entry writes to the target. A declared install is found from the intent alone, so
/// this is what tells it is really there.
fn files_check(
    name: &str,
    adapter: &dyn Adapter,
    installs: &[Install],
    intent: &Intent,
) -> Option<Check> {
    let files: BTreeSet<&str> = intent
        .entries()
        .iter()
        // A game's own file is made when it is written, so it need not be there.
        .filter(|entry| entry.target == name && !matches!(entry.scope, Scope::Game { .. }))
        .map(|entry| entry.key.file.as_str())
        .collect();
    if files.is_empty() || installs.is_empty() {
        return None;
    }
    let check = format!("files of {name}");
    let mut gaps = Vec::new();
    for install in installs {
        for file in &files {
            let gap = match adapter.file_path(install, file).as_ref() {
                None => match adapter.open(install, file) {
                    Err(err @ AdapterError::FileRefused { .. }) => err.to_string(),
                    _ => format!("emukeep does not know where {file} is"),
                },
                Some(path) if !path.is_absolute() => format!(
                    "{file} is at {}, which is relative: a `~` path needs HOME",
                    path.display()
                ),
                Some(path) if !Path::new(path).is_file() => match adapter.open(install, file) {
                    // A file the target makes when it is written needs not be there.
                    Ok(_) => continue,
                    Err(err @ AdapterError::FileRefused { .. }) => err.to_string(),
                    Err(_) => format!("{file} is not at {}", path.display()),
                },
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

/// A config in a second data root, which the emulator reads when its environment differs from the
/// one emukeep ran in. Each pair is said once, however many installs share it.
fn other_config_check(name: &str, adapter: &dyn Adapter, installs: &[Install]) -> Option<Check> {
    let mut pairs = Vec::new();
    for install in installs {
        if let Some(pair) = adapter.other_config(install)
            && !pairs.contains(&pair)
        {
            pairs.push(pair);
        }
    }
    if pairs.is_empty() {
        return None;
    }
    let said: Vec<String> = pairs
        .iter()
        .map(|pair| {
            format!(
                "emukeep writes {} and {} exists too",
                pair.written.display(),
                pair.other.display()
            )
        })
        .collect();
    Some(
        Check::new(format!("data root of {name}"), Status::Warning, said.join("; ")).fix(format!(
            "{name} reads only one of them: it is the other when it starts with a different XDG_CONFIG_HOME; remove the one it does not use"
        )),
    )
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
