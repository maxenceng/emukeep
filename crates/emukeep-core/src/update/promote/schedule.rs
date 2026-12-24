//! The schedule: a systemd user timer starts `emukeep update --scheduled` every day, and that run
//! acts only when the last good run is a week old or more, as emu-update.sh's timer did. A run is
//! good when no emulator failed; one held back by `check-update` is no failure.

use std::fs;
use std::path::Path;

use super::store::{Store, write_file};

/// How old the last good run is before a scheduled run acts.
pub const SCHEDULE_DAYS: u64 = 7;
const DAY: u64 = 86_400;
const STAMP: &str = "last-good-run";
const SERVICE: &str = "emukeep-update.service";
const TIMER: &str = "emukeep-update.timer";

/// When the last good run was.
pub struct Schedule<'a> {
    store: &'a Store,
}

impl<'a> Schedule<'a> {
    pub fn of(store: &'a Store) -> Self {
        Self { store }
    }

    /// Seconds since the Unix epoch of the last good run; `None` when there was none, or the stamp
    /// cannot be read.
    pub fn last_good(&self) -> Option<u64> {
        fs::read_to_string(self.store.root().join(STAMP))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Whether a scheduled run at `now` acts: with no good run known, or the last one
    /// [`SCHEDULE_DAYS`] old or more.
    pub fn due(&self, now: u64) -> bool {
        self.last_good()
            .is_none_or(|last| now.saturating_sub(last) >= SCHEDULE_DAYS * DAY)
    }

    pub fn record_good(&self, now: u64) -> Result<(), String> {
        write_file(
            &self.store.root().join(STAMP),
            format!("{now}\n").as_bytes(),
        )
    }
}

/// Writes the timer and its service into `units` (`~/.config/systemd/user`), the service starting
/// `exe`, then enables the timer through `systemctl` (given the arguments after `systemctl`).
pub fn install_timer(
    units: &Path,
    exe: &Path,
    systemctl: &dyn Fn(&[&str]) -> Result<(), String>,
) -> Result<String, String> {
    let exe_text = exe.to_string_lossy();
    if exe_text.contains(['"', '\\', '\n', '%']) {
        return Err(format!(
            "{} cannot be written into a unit file as it is: move emukeep to a plain path",
            exe.display()
        ));
    }
    let service = format!(
        "[Unit]\n\
         Description=Update the emulators emukeep follows and re-apply your settings\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart=\"{exe_text}\" update --scheduled\n\
         Nice=10\n\
         IOSchedulingClass=idle\n\
         TimeoutStartSec=1h\n"
    );
    let timer = format!(
        "[Unit]\n\
         Description=Daily check for emulator updates (emukeep acts at most once every {SCHEDULE_DAYS} days)\n\
         \n\
         [Timer]\n\
         OnCalendar=daily\n\
         OnBootSec=10min\n\
         Persistent=true\n\
         RandomizedDelaySec=30min\n\
         \n\
         [Install]\n\
         WantedBy=timers.target\n"
    );
    write_file(&units.join(SERVICE), service.as_bytes())?;
    write_file(&units.join(TIMER), timer.as_bytes())?;
    systemctl(&["--user", "daemon-reload"])?;
    systemctl(&["--user", "enable", "--now", TIMER])?;
    Ok(format!(
        "{TIMER} is installed in {} and enabled: it runs daily, and updates when the last good run is {SCHEDULE_DAYS} days old or more",
        units.display()
    ))
}
