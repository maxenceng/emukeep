//! The checks of `import` that are about PS3 files: RPCS3 and its version, the drive it installs
//! into, and PS3Dec, which only an RPCS3 that does not boot encrypted disc images needs.

use super::{Check, Machine, Status};
use crate::adapters::version::Ability;
use crate::import::ps3::{Rpcs3Facts, facts_of};
use rustix::fs::{Access, access};

/// The PS3 checks, all warnings: without RPCS3 every PS3 item waits in the watch folder, without its
/// drive each item that installs into it fails, and the import of every other system goes on.
pub(super) fn checks(machine: &Machine<'_>) -> Vec<Check> {
    let version_of =
        |install: &crate::adapters::Rpcs3Install| machine.import.rpcs3_version(install);
    let facts = facts_of(
        machine.adapters.esde().as_ref(),
        machine.adapters.rpcs3().as_ref(),
        &version_of,
    );
    let rpcs3 = match &facts.rpcs3 {
        Ok(rpcs3) => rpcs3,
        Err(why) => {
            return vec![
                Check::new("RPCS3", Status::Warning, format!("{why}: PS3 items wait in the watch folder"))
                    .fix("install RPCS3 (an AppImage in ~/Applications, or the Flatpak net.rpcs3.RPCS3) and run it once"),
            ];
        }
    };
    vec![installed(rpcs3), drive(rpcs3), ps3dec(machine, rpcs3)]
}

fn installed(rpcs3: &Rpcs3Facts) -> Check {
    let name = "RPCS3";
    let what = rpcs3.install.describe();
    match &rpcs3.version {
        Ok(_) => Check::new(
            name,
            Status::Ready,
            format!(
                "{what}, version {}",
                rpcs3.version_text().unwrap_or_default()
            ),
        ),
        Err(why) => Check::new(
            name,
            Status::Warning,
            format!("{what}; {why}, so it is taken to boot no disc image"),
        )
        .fix("update RPCS3, or check that it starts"),
    }
}

fn drive(rpcs3: &Rpcs3Facts) -> Check {
    let name = "RPCS3 dev_hdd0";
    let folder = match &rpcs3.dev_hdd0 {
        Ok(folder) => folder,
        Err(why) => {
            return Check::new(
                name,
                Status::Warning,
                format!("{why}: every PS3 item fails"),
            );
        }
    };
    if !folder.is_dir() {
        return Check::new(
            name,
            Status::Warning,
            format!("{} was not found: every PS3 item fails", folder.display()),
        )
        .fix("run RPCS3 once, or create the folder its vfs.yml names");
    }
    match access(folder, Access::WRITE_OK) {
        Ok(()) => Check::new(name, Status::Ready, folder.display().to_string()),
        Err(err) => Check::new(
            name,
            Status::Warning,
            format!(
                "{} is not writable: {err}; every PS3 item fails",
                folder.display()
            ),
        ),
    }
}

fn ps3dec(machine: &Machine<'_>, rpcs3: &Rpcs3Facts) -> Check {
    let name = "PS3Dec";
    let lacks = match rpcs3.lacks(Ability::BootsEncryptedIso) {
        Ok(Some(lacks)) => lacks,
        Ok(None) => {
            return Check::new(
                name,
                Status::Ready,
                format!(
                    "not needed: RPCS3 {} boots encrypted disc images with their .dkey",
                    rpcs3.version_text().unwrap_or_default()
                ),
            );
        }
        Err(err) => return Check::new(name, Status::Missing, err.to_string()),
    };
    match machine.import.ps3dec() {
        Ok(program) => Check::new(
            name,
            Status::Ready,
            format!(
                "found at {}; needed for encrypted disc images: {lacks}",
                program.display()
            ),
        ),
        Err(why) => Check::new(
            name,
            Status::Warning,
            format!("{why}; needed for encrypted disc images: {lacks}"),
        )
        .fix("install PS3Dec (your distribution's package), or update RPCS3"),
    }
}
