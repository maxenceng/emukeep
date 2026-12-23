//! The checks of `check-update` and `update`: gamescope's headless backend for a target whose
//! build needs a window, a Flatpak new enough to run an app folder for a target installed as one,
//! GitHub's API and its rate limit for `--candidate`, and the room a candidate takes.
//!
//! What the machine has is asked of an [`UpdateTools`], and only when the intent names an emulator
//! a probe can use it for.

use super::{Check, Machine, Status};
use crate::adapters::{InstallKind, StartMode};
use crate::intent::{Intent, TargetKind};
use crate::update::Budget;

/// The oldest Flatpak that runs an app folder with `--app-path` and `--nofilesystem`.
pub const FLATPAK_MINIMUM: [u64; 3] = [1, 14, 10];
/// Fewer requests than this left of GitHub's rate limit is a warning.
const LOW_BUDGET: u64 = 10;
/// Less free room than this where candidates are kept is a warning: a build is about 150 MB.
const LOW_SPACE: u64 = 1_000_000_000;

/// What the machine says about the tools a probe needs. Asked when the checks run, so a command
/// that is not about `check-update` reaches no network.
pub trait UpdateTools {
    /// Whether gamescope is installed and has a headless backend; the reason when not.
    fn gamescope(&self) -> Result<(), String>;
    /// The version of Flatpak, as numbers; the reason when there is none.
    fn flatpak(&self) -> Result<Vec<u64>, String>;
    /// What is left of GitHub's rate limit; the reason when GitHub cannot be reached.
    fn github(&self) -> Result<Budget, String>;
    /// The bytes free where candidates are kept; the reason when that cannot be told.
    fn free_space(&self) -> Result<u64, String>;
}

/// The checks of every emulator the intent names, and of the machine; `None` when it names none.
pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Option<Vec<Check>> {
    let mut checks = Vec::new();
    let mut any = false;
    let mut gamescope = None;
    let mut flatpak = None;
    for (name, target) in intent.targets() {
        if target.kind != TargetKind::Emulator {
            continue;
        }
        let Some(adapter) = machine.adapters.adapter(name, target) else {
            continue;
        };
        any = true;
        let channel = intent.update_channel(name);
        if let Some(why) = crate::update::unknown_channel(name, &channel.name) {
            checks.push(
                Check::new(format!("update channel for {name}"), Status::Missing, why)
                    .fix(format!(
                        "set [update.{name}] channel in emukeep.toml to one of these"
                    ))
                    .of(name),
            );
        }
        let installs = adapter.installs();
        let windowed = installs.iter().any(|install| {
            adapter
                .probe_recipe(install)
                .is_ok_and(|recipe| recipe.start == StartMode::NestedDisplay)
        });
        if windowed {
            let found = gamescope.get_or_insert_with(|| machine.update.gamescope());
            checks.push(
                match found {
                    Ok(()) => Check::new(
                        format!("gamescope for {name}"),
                        Status::Ready,
                        "gamescope runs with --backend headless",
                    ),
                    Err(why) => Check::new(
                        format!("gamescope for {name}"),
                        Status::Missing,
                        why.clone(),
                    )
                    .fix("install gamescope (3.12 or newer, with the headless backend)"),
                }
                .of(name),
            );
        }
        if installs
            .iter()
            .any(|install| install.kind == InstallKind::Flatpak)
        {
            let found = flatpak.get_or_insert_with(|| machine.update.flatpak());
            checks.push(flatpak_check(name, found).of(name));
        }
    }
    if !any {
        return None;
    }
    checks.push(github_check(&machine.update.github()));
    checks.push(space_check(&machine.update.free_space()));
    Some(checks)
}

fn flatpak_check(name: &str, found: &Result<Vec<u64>, String>) -> Check {
    let check = format!("flatpak for {name}");
    let minimum = FLATPAK_MINIMUM.map(|n| n.to_string()).join(".");
    match found {
        Ok(version) if version.as_slice() >= FLATPAK_MINIMUM.as_slice() => Check::new(
            check,
            Status::Ready,
            format!(
                "flatpak {} runs an app folder",
                version.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
            ),
        ),
        Ok(version) => Check::new(
            check,
            Status::Missing,
            format!(
                "flatpak {} is older than {minimum}, which `--app-path` with `--nofilesystem` needs",
                version.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
            ),
        )
        .fix(format!("update Flatpak to {minimum} or newer")),
        Err(why) => Check::new(check, Status::Missing, why.clone())
            .fix(format!("install Flatpak {minimum} or newer")),
    }
}

fn github_check(found: &Result<Budget, String>) -> Check {
    let name = "GitHub API for --candidate";
    match found {
        Ok(budget) if budget.remaining >= LOW_BUDGET => Check::new(
            name,
            Status::Ready,
            format!(
                "reachable, {} of {} requests left until {}",
                budget.remaining, budget.limit, budget.resets
            ),
        ),
        Ok(budget) => Check::new(
            name,
            Status::Warning,
            format!(
                "only {} of {} requests are left until {}",
                budget.remaining, budget.limit, budget.resets
            ),
        )
        .fix("set GITHUB_TOKEN for a higher limit, or probe a build with --build"),
        Err(why) => Check::new(name, Status::Warning, format!("not reachable: {why}"))
            .fix("check the network; --build probes a build you already have"),
    }
}

fn space_check(found: &Result<u64, String>) -> Check {
    let name = "disk space for candidates";
    match found {
        Ok(free) if *free >= LOW_SPACE => Check::new(
            name,
            Status::Ready,
            format!("{} MB free in ~/.cache/emukeep", free / 1_000_000),
        ),
        Ok(free) => Check::new(
            name,
            Status::Warning,
            format!("only {} MB free in ~/.cache/emukeep", free / 1_000_000),
        )
        .fix("free some room: a candidate is about 150 MB and is kept"),
        Err(why) => Check::new(name, Status::Warning, why.clone())
            .fix("make sure ~/.cache/emukeep can be created"),
    }
}
