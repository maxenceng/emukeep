//! The checks of each target the intent names: its installs, the files its entries write, the
//! translations they need, and whether it runs. `apply`, `launch` and `pads` all write the
//! targets' configs, so each of them lists these.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use super::first_run::FirstRun;
use super::{Check, Machine, Status, translations};
use crate::adapters::{Adapter, AdapterError, Install, InstallKind, RunState};
use crate::apply;
use crate::display::Matched;
use crate::intent::Intent;

/// The checks of every target; `None` when the intent names no target.
pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Option<Vec<Check>> {
    if intent.targets().is_empty() {
        return None;
    }
    let mut checks = Vec::new();
    let display = (machine.display)(intent).ok().flatten();
    let gamescope = OnceCell::new();
    let gamescope = || {
        gamescope
            .get_or_init(|| machine.update.first_run_gamescope())
            .clone()
    };
    let mut without_gamescope = None;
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
        let first_run = FirstRun::of(
            name,
            adapter.as_ref(),
            &installs,
            intent,
            display.as_ref(),
            &gamescope,
        );
        if let Some(why) = &first_run.without_gamescope {
            without_gamescope = Some(why.clone());
        }
        let target_checks = [
            Some(installs_check(name, adapter.as_ref(), &installs)),
            files_check(
                name,
                adapter.as_ref(),
                &installs,
                intent,
                display.as_ref(),
                &first_run,
            ),
            translations::check(name, adapter.as_ref(), &installs, intent),
            entries_check(name, adapter.as_ref(), &installs, intent),
            other_config_check(name, adapter.as_ref(), &installs),
            Some(run_state_check(name, adapter.as_ref(), machine)),
        ];
        checks.extend(target_checks.into_iter().flatten().map(|c| c.of(name)));
    }
    if let Some(why) = without_gamescope {
        checks.push(
            Check::new("gamescope for a first run", Status::Warning, why)
                .fix("install gamescope (3.12 or newer, with the headless backend)"),
        );
    }
    Some(checks)
}

/// Every file the target's entries write, in every install (but a game's own), is where `apply`
/// will open it, or is one a first run creates; `None` when no entry writes to the target and no
/// first run is needed. A declared install is found from the intent alone, so this is what tells
/// it is really there.
fn files_check(
    name: &str,
    adapter: &dyn Adapter,
    installs: &[Install],
    intent: &Intent,
    display: Option<&Matched>,
    first_run: &FirstRun,
) -> Option<Check> {
    // A game's own file is made when it is written, so it need not be there, and another
    // profile's entries are not written now.
    let files: BTreeSet<&str> = apply::global_entries(intent, name, display)
        .into_iter()
        .map(|entry| entry.key.file.as_str())
        .collect();
    if installs.is_empty() || (files.is_empty() && first_run.pending.is_empty()) {
        return None;
    }
    let check = format!("files of {name}");
    let mut gaps = Vec::new();
    // Whether every gap is a file a first run makes.
    let mut made = !first_run.pending.is_empty();
    for install in installs {
        for file in &files {
            let mut run_makes = false;
            let gap = match adapter.file_path(install, file) {
                Err(AdapterError::UnknownFile { .. }) => {
                    format!("emukeep does not know where {file} is")
                }
                Err(err) => err.to_string(),
                Ok(path) if !path.is_absolute() => format!(
                    "{file} is at {}, which is relative: a `~` path needs HOME",
                    path.display()
                ),
                Ok(path) if !path.is_file() => match adapter.open(install, file) {
                    // A file the target makes when it is written needs not be there.
                    Ok(_) => continue,
                    Err(err @ AdapterError::FileRefused { .. }) => err.to_string(),
                    Err(_) => {
                        run_makes = first_run.makes(adapter, install, &path);
                        format!("{file} is not at {}", path.display())
                    }
                },
                Ok(_) => continue,
            };
            made &= run_makes;
            if !gaps.contains(&gap) {
                gaps.push(gap);
            }
        }
    }
    let fix = format!(
        "start {name} once so it writes its config, or correct the path in emulators/{name}.toml"
    );
    if made {
        let found = if gaps.is_empty() {
            format!("{name} has no config yet")
        } else {
            gaps.join("; ")
        };
        return Some(match &first_run.cause {
            None => Check::new(
                check,
                Status::Warning,
                format!("{found}; apply will start {name} once to create its config"),
            ),
            // `apply` knows the pads, and refuses it when one is there.
            Some(why) if first_run.only_with_a_pad => Check::new(
                check,
                Status::Warning,
                format!("{found}, so no layout can be written: {why}"),
            )
            .fix(fix),
            Some(why) => Check::new(check, Status::Missing, format!("{found}; {why}")).fix(fix),
        });
    }
    Some(if gaps.is_empty() {
        Check::new(check, Status::Ready, format!("{} found", files.len()))
    } else {
        Check::new(check, Status::Missing, gaps.join("; ")).fix(fix)
    })
}

/// What the adapter refuses of the target's entries, as `apply` would; `None` when it has nothing
/// to say. What it only warns of is listed under a ready check: `apply` gives those warnings
/// itself, and would give them twice if this check were a warning.
fn entries_check(
    name: &str,
    adapter: &dyn Adapter,
    installs: &[Install],
    intent: &Intent,
) -> Option<Check> {
    let entries = intent.entries_of(name);
    let mut refused: Vec<String> = Vec::new();
    let mut warned: Vec<String> = Vec::new();
    for install in installs {
        let (said, to) = match adapter.check_entries(install, &entries) {
            Ok(warnings) => (warnings, &mut warned),
            Err(err) => (vec![err.to_string()], &mut refused),
        };
        for line in said {
            // Installs that share a config would otherwise say each line twice.
            if !to.contains(&line) {
                to.push(line);
            }
        }
    }
    let check = format!("entries of {name}");
    if !refused.is_empty() {
        return Some(
            Check::new(check, Status::Missing, refused.join("; ")).fix(format!(
                "correct what is named, in emulators/{name}.toml or in the file {name} keeps"
            )),
        );
    }
    if warned.is_empty() {
        return None;
    }
    let mut check = Check::new(check, Status::Ready, "apply writes them, and warns that");
    check.messages = warned;
    Some(check)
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
        InstallKind::Tarball => "tarball",
    }
}
