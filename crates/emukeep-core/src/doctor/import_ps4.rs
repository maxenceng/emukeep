//! The checks of `import` that are about PS4 files: shadPS4 and its install and addon dirs, the
//! `shadPS4 Game Serial` command of ES-DE's `ps4` system, and `ps4-pkg-tool`.
//!
//! All are warnings: without one, PS4 items stay in the watch folder (or, for the tool, only
//! packages fail), and the import of every other system goes on.

use std::path::{Path, PathBuf};

use rustix::fs::{Access, access};

use super::{Check, Machine, Status};
use crate::import::ps4::{BY_SERIAL, Facts, Shadps4Facts, facts_of};
use crate::intent::Intent;

pub(super) fn checks(machine: &Machine<'_>, intent: &Intent, home: &Path) -> Vec<Check> {
    let facts = facts_of(
        machine.adapters.esde().as_ref(),
        machine.adapters.shadps4().as_ref(),
    );
    let mut checks = Vec::new();
    match &facts.shadps4 {
        Ok(shadps4) => {
            checks.push(installed(shadps4));
            checks.push(install_dirs(shadps4));
            checks.push(addon_dir(shadps4));
        }
        Err(why) => checks.push(
            Check::new(
                "shadPS4",
                Status::Warning,
                format!("{why}: PS4 items are left in the watch folder"),
            )
            .fix("install shadPS4 (an AppImage in ~/Applications, or the Flatpak net.shadps4.shadPS4) and run it once"),
        ),
    }
    checks.push(command(&facts));
    checks.push(tool(machine, intent, home));
    checks
}

fn installed(shadps4: &Shadps4Facts) -> Check {
    Check::new("shadPS4", Status::Ready, shadps4.install.describe())
}

/// A folder that is there and writable, or what is wrong with it.
fn usable(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!(
            "{} was not found: nothing can be placed there",
            dir.display()
        ));
    }
    access(dir, Access::WRITE_OK).map_err(|err| format!("{} is not writable: {err}", dir.display()))
}

fn dirs_check(name: &str, dirs: &Result<Vec<PathBuf>, String>) -> Check {
    let dirs = match dirs {
        Ok(dirs) => dirs,
        Err(why) => {
            return Check::new(
                name,
                Status::Warning,
                format!("{why}: PS4 items are left in the watch folder"),
            )
            .fix("set it in shadPS4's settings (Settings, General)");
        }
    };
    let problems: Vec<String> = dirs.iter().filter_map(|dir| usable(dir).err()).collect();
    if problems.is_empty() {
        let each: Vec<String> = dirs.iter().map(|dir| dir.display().to_string()).collect();
        return Check::new(name, Status::Ready, each.join(", "));
    }
    Check::new(name, Status::Warning, problems.join("; "))
        .fix("create the folder and give your user write access to it")
}

fn install_dirs(shadps4: &Shadps4Facts) -> Check {
    dirs_check("shadPS4 install dir", &shadps4.install_dirs)
}

fn addon_dir(shadps4: &Shadps4Facts) -> Check {
    dirs_check(
        "shadPS4 addon dir",
        &shadps4.addon_dir.clone().map(|dir| vec![dir]),
    )
}

fn command(facts: &Facts) -> Check {
    let name = "ES-DE command: ps4";
    match facts.missing_command() {
        Some(why) => Check::new(
            name,
            Status::Warning,
            format!("{why}: PS4 items are left in the watch folder"),
        )
        .fix(format!(
            "add a ps4 system with a \"{BY_SERIAL}\" command to {}",
            crate::import::ps4::CUSTOM_SYSTEMS_FILE
        )),
        None => Check::new(name, Status::Ready, BY_SERIAL),
    }
}

fn tool(machine: &Machine<'_>, intent: &Intent, home: &Path) -> Check {
    let configured = intent.ps4_pkg_tool_program(home);
    match machine.import.ps4_pkg_tool(configured.as_deref()) {
        Ok(program) => Check::new(
            "ps4-pkg-tool",
            Status::Ready,
            format!("found at {}", program.display()),
        ),
        Err(why) => Check::new(
            "ps4-pkg-tool",
            Status::Warning,
            format!("{why}: packages will fail, and extracted folders still import"),
        )
        .fix(
            "install ps4-pkg-tool, or set [import.tools] ps4-pkg-tool in emukeep.toml to its path",
        ),
    }
}
