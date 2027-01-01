use super::{Check, Machine, Status};
use std::path::Path;

use crate::adapters::{Deployment, Install, InstallKind, Installation, StartMode};
use crate::intent::{Intent, TargetKind};
use crate::update::{Budget, PolkitAnswer};

pub const FLATPAK_MINIMUM: [u64; 3] = [1, 14, 10];
const LOW_BUDGET: u64 = 10;
const RUNTIME_ROOM: u64 = 3;
const LOW_SPACE: u64 = 1_000_000_000;

pub trait UpdateTools {
    fn gamescope(&self) -> Result<(), String>;
    fn first_run_gamescope(&self) -> Result<(), String> {
        self.gamescope()
    }
    fn flatpak(&self) -> Result<Vec<u64>, String>;
    fn github(&self) -> Result<Budget, String>;
    fn free_space(&self) -> Result<u64, String>;
    fn ostree(&self) -> Result<(), String>;
    fn tip_runtime(
        &self,
        installation: Installation,
        app_ref: &str,
    ) -> Result<Option<RuntimeNeed>, String>;
    fn free_space_at(&self, path: &Path) -> Result<u64, String>;
    fn polkit(&self) -> Result<PolkitAnswer, String>;
    fn notify_send(&self) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeNeed {
    pub runtime: String,
    pub download: u64,
}

pub fn tip_runtime(
    flatpak: &dyn crate::update::Flatpak,
    installation: Installation,
    app_ref: &str,
) -> Result<Option<RuntimeNeed>, String> {
    let tip = flatpak
        .remote_info(installation, crate::update::REMOTE, app_ref, None)
        .map_err(|why| match why {
            crate::update::Lookup::Missing(why) | crate::update::Lookup::Failed(why) => why,
        })?;
    let Some(runtime) = tip.runtime else {
        return Ok(None);
    };
    if flatpak.has_runtime(&runtime)? {
        return Ok(None);
    }
    let download = flatpak.runtime_download(installation, crate::update::REMOTE, &runtime)?;
    Ok(Some(RuntimeNeed { runtime, download }))
}

pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Option<Vec<Check>> {
    let mut checks = Vec::new();
    let mut any = false;
    let mut system_flatpaks = Vec::new();
    let mut gamescope = None;
    let mut flatpak = None;
    for (name, target) in intent.targets() {
        if target.kind != TargetKind::Emulator {
            continue;
        }
        let Some(adapter) = machine.adapters.adapter(name, target) else {
            continue;
        };
        if !adapter.can_probe() {
            continue;
        }
        any = true;
        let channel = intent.update_channel(name);
        let followed = adapter.launched();
        let flatpak_followed = followed.as_ref().and_then(Install::deployment);
        let wrong_channel = match flatpak_followed {
            Some(deployment) => branch_mismatch(name, &channel, deployment),
            None => crate::update::unknown_channel(name, &channel.name).map(|why| {
                (
                    why,
                    format!("set [update.{name}] channel in emukeep.toml to one of these"),
                )
            }),
        };
        if let Some((why, fix)) = wrong_channel {
            checks.push(
                Check::new(format!("update channel for {name}"), Status::Missing, why)
                    .fix(fix)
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
            checks.push(ostree_check(name, &machine.update.ostree()).of(name));
        }
        if let Some(install) = followed
            .as_ref()
            .filter(|install| install.deployment().is_some())
        {
            checks.extend(runtime_check(name, install, machine));
        }
        if flatpak_followed
            .is_some_and(|deployment| deployment.installation == Installation::System)
        {
            system_flatpaks.push(name.as_str());
        }
    }
    if !any {
        return None;
    }
    checks.push(github_check(&machine.update.github()));
    checks.push(space_check(&machine.update.free_space()));
    if !system_flatpaks.is_empty() {
        checks.push(polkit_check(&system_flatpaks, &machine.update.polkit()));
    }
    checks.push(notify_check(&machine.update.notify_send()));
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

fn branch_mismatch(
    name: &str,
    channel: &crate::intent::UpdateChannel,
    deployment: &Deployment,
) -> Option<(String, String)> {
    let deployed = deployment.deployed.as_ref()?;
    channel.off_branch(&deployed.branch).then(|| {
        (
            format!(
                "{name} is installed from the branch {}, and a Flatpak is followed on that branch: there is no channel \"{}\"",
                deployed.branch, channel.name
            ),
            format!(
                "remove channel from [update.{name}] in emukeep.toml, or set it to \"{}\"",
                deployed.branch
            ),
        )
    })
}

fn ostree_check(name: &str, found: &Result<(), String>) -> Check {
    let check = format!("ostree for {name}");
    match found {
        Ok(()) => Check::new(
            check,
            Status::Ready,
            "ostree is on PATH, to check a commit out",
        ),
        Err(why) => Check::new(check, Status::Missing, why.clone())
            .fix("install ostree (the package that has the `ostree` command, often `ostree`)"),
    }
}

fn runtime_check(name: &str, install: &Install, machine: &Machine<'_>) -> Option<Check> {
    let (deployment, app_ref) = (install.deployment()?, install.app_ref()?);
    let check = format!("runtime space for {name}");
    let need = match machine
        .update
        .tip_runtime(deployment.installation, &app_ref)
    {
        Ok(Some(need)) => need,
        Ok(None) => return None,
        Err(why) => {
            return Some(
                Check::new(
                    check,
                    Status::Warning,
                    format!("the runtime the newest {name} needs cannot be told: {why}"),
                )
                .of(name),
            );
        }
    };
    let label = runtime_label(&need.runtime);
    let size = crate::update::size_text(need.download);
    let room = machine.update.free_space_at(&deployment.root);
    Some(
        match room {
            Ok(free) if free >= need.download.saturating_mul(RUNTIME_ROOM) => Check::new(
                check,
                Status::Ready,
                format!(
                    "the newest {name} needs runtime {label}, which is not installed: {size} to download, {} MB free in {}",
                    free / 1_000_000,
                    deployment.root.display()
                ),
            ),
            Ok(free) => Check::new(
                check,
                Status::Warning,
                format!(
                    "the newest {name} needs runtime {label}, which is not installed: {size} to download and only {} MB free in {}",
                    free / 1_000_000,
                    deployment.root.display()
                ),
            )
            .fix("free some room, or probe with --no-runtime-install"),
            Err(why) => Check::new(
                check,
                Status::Warning,
                format!(
                    "the newest {name} needs runtime {label}, which is not installed ({size} to download), and the room cannot be told: {why}"
                ),
            )
            .fix("probe with --no-runtime-install to install nothing"),
        }
        .of(name),
    )
}

fn runtime_label(runtime: &str) -> String {
    let parts: Vec<&str> = runtime.split('/').collect();
    match parts.as_slice() {
        [id, _arch, branch] => format!("{id}//{branch}"),
        _ => runtime.to_owned(),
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

fn polkit_check(names: &[&str], found: &Result<PolkitAnswer, String>) -> Check {
    let check = "polkit for system Flatpak updates";
    let which = names.join(", ");
    let fix = "run emukeep update from your desktop session, or reinstall the app in the user \
               installation (flatpak install --user flathub <app>)";
    match found {
        Ok(PolkitAnswer::Authorised) => Check::new(
            check,
            Status::Ready,
            format!("an update of {which} (system installation) is allowed here with no prompt"),
        ),
        Ok(PolkitAnswer::NeedsPassword) => Check::new(
            check,
            Status::Warning,
            format!(
                "polkit asks for a password to update {which} (system installation) from here, \
                 which an unattended update cannot give: their update fails in this context"
            ),
        )
        .fix(fix),
        Ok(PolkitAnswer::Refused) => Check::new(
            check,
            Status::Warning,
            format!(
                "polkit does not allow an update of {which} (system installation) from here: \
                 their update fails in this context"
            ),
        )
        .fix(fix),
        Err(why) => Check::new(
            check,
            Status::Warning,
            format!(
                "whether {which} (system installation) can be updated from here cannot be told: {why}"
            ),
        )
        .fix("install polkit's pkcheck, or run emukeep update from your desktop session"),
    }
}

fn notify_check(found: &Result<(), String>) -> Check {
    let check = "notify-send for update notifications";
    match found {
        Ok(()) => Check::new(
            check,
            Status::Ready,
            "update shows desktop notifications through notify-send",
        ),
        Err(why) => Check::new(
            check,
            Status::Warning,
            format!("{why}: update runs, and shows no desktop notification"),
        )
        .fix("install notify-send (the libnotify package, often libnotify-bin or libnotify)"),
    }
}
