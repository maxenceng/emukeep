use std::fs;
use std::path::Path;

use super::store::{Store, write_file};
use crate::systemd::{Answer, enable_now, exec_start, write_units};

pub const SCHEDULE_DAYS: u64 = 7;
const DAY: u64 = 86_400;
const STAMP: &str = "last-good-run";
const SERVICE: &str = "emukeep-update.service";
const TIMER: &str = "emukeep-update.timer";

pub struct Schedule<'a> {
    store: &'a Store,
}

impl<'a> Schedule<'a> {
    pub fn of(store: &'a Store) -> Self {
        Self { store }
    }

    pub fn last_good(&self) -> Option<u64> {
        fs::read_to_string(self.store.root().join(STAMP))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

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

pub fn install_timer(
    units: &Path,
    exe: &Path,
    systemctl: &dyn Fn(&[&str]) -> Result<Answer, String>,
) -> Result<String, String> {
    let exe_text = exec_start(exe)?;
    let service = format!(
        "[Unit]\n\
         Description=Update the emulators emukeep follows and re-apply your settings\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart={exe_text} update --scheduled\n\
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
    write_units(units, &[(SERVICE, service), (TIMER, timer)])?;
    enable_now(systemctl, &[TIMER])?;
    Ok(format!(
        "{TIMER} is installed in {} and enabled: it runs daily, and updates when the last good run is {SCHEDULE_DAYS} days old or more",
        units.display()
    ))
}
