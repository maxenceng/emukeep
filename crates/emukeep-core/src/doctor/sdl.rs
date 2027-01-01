use super::{Check, Machine, Status};
use crate::intent::Intent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SdlFinding {
    NotApplicable,
    NotChecked,
    Installs(Vec<SdlInstall>),
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdlInstall {
    pub label: String,
    pub emulator_sdl_major: u8,
    pub result: SdlResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SdlResult {
    OwnCopy {
        library: String,
    },
    InSandbox {
        app_id: String,
    },
    HostCopy {
        library: String,
        own_failed: Vec<String>,
    },
    NoCopy {
        tried: Vec<String>,
    },
}

pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Vec<Check> {
    let mut checks = Vec::new();
    for (name, target) in intent.targets() {
        let Some(adapter) = machine.adapters.adapter(name, target) else {
            continue;
        };
        match (machine.sdl)(name, adapter.as_ref()) {
            SdlFinding::Installs(installs) if !installs.is_empty() => {
                checks.push(check(name, &installs).of(name));
            }
            SdlFinding::Unknown(why) => {
                checks.push(Check::new("SDL3 loadable", Status::Missing, why).of(name));
            }
            SdlFinding::Installs(_) | SdlFinding::NotApplicable | SdlFinding::NotChecked => {}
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

pub(super) fn for_apply(machine: &Machine<'_>, intent: &Intent, checks: &[Check]) -> Vec<Check> {
    checks
        .iter()
        .filter(|check| {
            let Some(name) = check.target.as_deref() else {
                return false;
            };
            let Some(target) = intent.targets().get(name) else {
                return false;
            };
            let Some(adapter) = machine.adapters.adapter(name, target) else {
                return false;
            };
            let systems = adapter.layout_systems();
            adapter.layout_needs_pad_id()
                && intent
                    .layouts()
                    .iter()
                    .any(|layout| systems.contains(&layout.system.as_str()))
        })
        .cloned()
        .map(|mut check| {
            if check.status == Status::Missing {
                check.status = Status::Warning;
                check.detail = format!(
                    "{}; the layout of {} is skipped with a warning and the rest of it is still written",
                    check.detail,
                    check.target.as_deref().unwrap_or_default()
                );
            }
            check
        })
        .collect()
}
