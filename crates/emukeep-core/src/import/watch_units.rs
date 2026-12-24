//! `import --install-watch`: the systemd user units that start an import when a watch folder
//! changes, with a timer as the fallback.

use std::fs;
use std::path::Path;

use crate::systemd::{Answer, enable_now, exec_start, is_enabled, path_text, write_units};

const PATH: &str = "emukeep-import.path";
const SERVICE: &str = "emukeep-import.service";
const TIMER: &str = "emukeep-import.timer";
/// The units of the emuscripts setup this one replaces. They are the user's: never touched.
const EMUSCRIPTS: [&str; 2] = ["emu-import.path", "emu-import.timer"];

/// Writes the `.path`, `.service` and `.timer` units into `units` (`~/.config/systemd/user`), makes
/// the watch `folders`, and enables the path and the timer through `systemctl`. Refused, with
/// nothing written, while emuscripts' own units are enabled: two importers would race.
pub fn install_watch(
    units: &Path,
    exe: &Path,
    folders: &[std::path::PathBuf],
    systemctl: &dyn Fn(&[&str]) -> Result<Answer, String>,
) -> Result<String, String> {
    let mut enabled = Vec::new();
    for unit in EMUSCRIPTS {
        if is_enabled(systemctl, unit)? {
            enabled.push(unit);
        }
    }
    if !enabled.is_empty() {
        let names: Vec<String> = enabled
            .iter()
            .map(|unit| format!("{unit} is enabled"))
            .collect();
        return Err(format!(
            "{}: emuscripts would import the same files. Turn them off first with `systemctl --user disable --now {}`, then run this again",
            names.join(" and "),
            EMUSCRIPTS.join(" ")
        ));
    }
    let exe_text = exec_start(exe)?;
    let watched = folders
        .iter()
        .map(|folder| path_text(folder).map(|text| format!("PathChanged={text}\n")))
        .collect::<Result<String, String>>()?;
    let path = format!(
        "[Unit]\nDescription=Watch the folders games are downloaded into\n\n\
         [Path]\n{watched}Unit={SERVICE}\n\n\
         [Install]\nWantedBy=default.target\n"
    );
    let service = format!(
        "[Unit]\nDescription=Import downloaded games into the emulation library\n\n\
         [Service]\nType=oneshot\nExecStart={exe_text} import\nNice=10\nIOSchedulingClass=idle\nTimeoutStartSec=7h\n"
    );
    let timer = format!(
        "[Unit]\nDescription=Periodic fallback run of the game import\n\n\
         [Timer]\nOnBootSec=2min\nOnUnitInactiveSec=15min\nUnit={SERVICE}\n\n\
         [Install]\nWantedBy=timers.target\n"
    );
    write_units(units, &[(PATH, path), (SERVICE, service), (TIMER, timer)])?;
    for folder in folders {
        fs::create_dir_all(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    }
    enable_now(systemctl, &[PATH, TIMER])?;
    Ok(format!(
        "{PATH} and {TIMER} are installed in {} and enabled: an import runs when a watch folder changes, and every 15 minutes",
        units.display()
    ))
}
