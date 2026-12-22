//! Whether SDL3 loads for each emulator, which `launch` and `pads` need to list the pads
//! connected as the emulator sees them.
//!
//! Loading it is the business of the command that runs `doctor`, which hands in what it found for
//! each target as an [`SdlFinding`], so this context names no `controllers` type. The check is
//! listed under `launch` and `pads` and under no other feature, so it never stops `apply`.

use super::{Check, Machine, Status};
use crate::intent::Intent;

/// What loading one target's SDL3 found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SdlFinding {
    /// The target reads no input through SDL, or its adapter does not know how yet.
    NotApplicable,
    /// The command did not look: loading SDL is left to the commands that need it.
    NotChecked,
    /// What each install of the target found.
    Installs(Vec<SdlInstall>),
}

/// What loading the SDL3 of one install found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdlInstall {
    /// Which install, as `doctor` names it (`Flatpak`, `tarball`).
    pub label: String,
    /// The SDL major version the emulator reads input through.
    pub emulator_sdl_major: u8,
    pub result: SdlResult,
}

/// How the pads of an install can be listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SdlResult {
    /// The copy of libSDL3 the install ships loads.
    OwnCopy { library: String },
    /// The install's copy does not load on the host, and listing the pads inside its Flatpak
    /// sandbox works.
    InSandbox { app_id: String },
    /// Only the host's copy loads; `own_failed` is what was tried before it, and why each failed.
    HostCopy {
        library: String,
        own_failed: Vec<String>,
    },
    /// No copy loads; each is a path tried and why it failed.
    NoCopy { tried: Vec<String> },
}

/// The check of every target of the intent that has one.
pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Vec<Check> {
    let mut checks = Vec::new();
    for (name, target) in intent.targets() {
        let Some(adapter) = machine.adapters.adapter(name, target) else {
            continue;
        };
        if let SdlFinding::Installs(installs) = (machine.sdl)(name, adapter.as_ref())
            && !installs.is_empty()
        {
            checks.push(check(name, &installs).of(name));
        }
    }
    checks
}

fn check(name: &str, installs: &[SdlInstall]) -> Check {
    let mut lines = Vec::new();
    let mut messages = Vec::new();
    let mut status = Status::Ready;
    for install in installs {
        let label = &install.label;
        let sdl2 = if install.emulator_sdl_major == 2 {
            format!(
                "; {name} reads input through SDL2, so an id it writes may differ from the one SDL3 lists"
            )
        } else {
            String::new()
        };
        match &install.result {
            SdlResult::OwnCopy { library } => {
                lines.push(format!("{label}: its own copy loads ({library}){sdl2}"));
            }
            SdlResult::InSandbox { app_id } => lines.push(format!(
                "{label}: its own copy loads in the sandbox of {app_id}{sdl2}"
            )),
            SdlResult::HostCopy {
                library,
                own_failed,
            } => {
                status = status.max(Status::Warning);
                lines.push(format!(
                    "{label}: only the host's copy loads ({library}), so the pads listed may not be what {name} sees{sdl2}"
                ));
                messages.extend(own_failed.iter().map(|why| format!("{label}: {why}")));
            }
            SdlResult::NoCopy { tried } => {
                status = status.max(Status::Missing);
                lines.push(format!("{label}: no copy of libSDL3 loads{sdl2}"));
                messages.extend(tried.iter().map(|why| format!("{label}: tried {why}")));
            }
        }
    }
    let mut check = Check::new("SDL3 loadable", status, lines.join("; "));
    check.messages = messages;
    match status {
        Status::Ready => check,
        Status::Warning => check.fix(format!(
            "make the libSDL3 {name} ships load here, so the pads are listed as {name} sees them"
        )),
        Status::Missing => check.fix(
            "install SDL3 (the `sdl3` package of your distribution), or make the libSDL3 the emulator ships load",
        ),
    }
}
