//! The checks of `merge-discs`: ES-DE found, its ROM and media folders found and writable, and for
//! each system with a ROM folder the emulator ES-DE starts it with and whether sets merge.

use std::path::Path;

use rustix::fs::{Access, access};

use super::{Check, Machine, Status};
use crate::import::{self, Verdict};
use crate::intent::Intent;

const NAME: &str = "ES-DE";

/// `None` when nothing says the feature is used: no ES-DE on the machine and no `[multidisc]` in
/// the intent. The command refuses on its own then, as ES-DE is not found.
pub(super) fn checks(machine: &Machine<'_>, intent: &Intent) -> Option<Vec<Check>> {
    let esde = machine.adapters.esde()?;
    let library = esde.library();
    let wanted = intent.has_disc_groups() || intent.targets().contains_key("esde");
    if matches!(
        library,
        Err(crate::adapters::AdapterError::NoInstall { .. })
    ) && !wanted
    {
        return None;
    }
    let library = match library {
        Ok(library) => library,
        Err(crate::adapters::AdapterError::NoInstall { .. }) => {
            return Some(vec![
                Check::new(
                    NAME,
                    Status::Missing,
                    "ES-DE was not found: it has no folder in the home",
                )
                .fix("install ES-DE and run it once, or remove [multidisc] from the intent"),
            ]);
        }
        Err(err) => {
            return Some(vec![Check::new(
                NAME,
                Status::Missing,
                format!("ES-DE's settings cannot be read: {err}"),
            )]);
        }
    };
    let mut checks = vec![Check::new(NAME, Status::Ready, "found")];
    checks.push(folder("ES-DE ROM folder", &library.roms, true));
    checks.push(folder("ES-DE media folder", &library.media, false));
    for survey in import::survey(&library) {
        let emulator = survey.emulator.as_deref().unwrap_or("no emulator");
        let (status, detail) = match &survey.verdict {
            Ok(Verdict::Merge) => (
                Status::Ready,
                format!("merges its sets: {emulator} reads .m3u"),
            ),
            Ok(Verdict::Skip(why)) => (Status::Ready, format!("skipped ({emulator}): {why}")),
            Err(why) => (Status::Warning, format!("skipped: {why}")),
        };
        checks.push(Check::new(
            format!("merge-discs: {}", survey.system),
            status,
            detail,
        ));
    }
    Some(checks)
}

/// A folder that must be there and writable. The media folder may be missing (ES-DE makes it when
/// it first saves media, and there is nothing to carry over before): a warning, not a stop.
fn folder(name: &str, path: &Path, required: bool) -> Check {
    if !path.is_dir() {
        let (status, fix) = if required {
            (
                Status::Missing,
                "set ROMDirectory in ES-DE's settings, or create the folder",
            )
        } else {
            (
                Status::Warning,
                "ES-DE makes it when it saves media; set MediaDirectory in its settings otherwise",
            )
        };
        return Check::new(name, status, format!("{} was not found", path.display())).fix(fix);
    }
    match access(path, Access::WRITE_OK) {
        Ok(()) => Check::new(name, Status::Ready, path.display().to_string()),
        Err(err) => Check::new(
            name,
            Status::Missing,
            format!("{} is not writable: {err}", path.display()),
        )
        .fix("give your user write access to it"),
    }
}
