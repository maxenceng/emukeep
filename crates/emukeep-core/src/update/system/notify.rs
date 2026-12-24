//! Desktop notifications through `notify-send`, and whether polkit lets this process update a
//! system Flatpak without a prompt, asked of `pkcheck`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::update::promote::{Notify, Urgency};

/// How long `notify-send` is waited for: with no notification daemon it waits on D-Bus, and a run
/// does not wait with it.
const NOTIFY_WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);

/// `notify-send`. A notification that cannot be sent is dropped: `doctor` says when the program is
/// missing, and an update never fails for it.
pub struct SystemNotifier {
    program: PathBuf,
    wait: Duration,
}

impl SystemNotifier {
    /// `notify-send` from `PATH`.
    pub fn new() -> Self {
        Self::at(Path::new("notify-send"))
    }

    pub fn at(program: &Path) -> Self {
        Self {
            program: program.to_owned(),
            wait: NOTIFY_WAIT,
        }
    }

    /// The same notifier, giving `notify-send` up after `wait`.
    #[must_use]
    pub fn waiting(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }
}

impl Default for SystemNotifier {
    fn default() -> Self {
        Self::new()
    }
}

impl Notify for SystemNotifier {
    fn notify(&self, urgency: Urgency, title: &str, body: &str) {
        let urgency = match urgency {
            Urgency::Normal => "normal",
            Urgency::Critical => "critical",
        };
        let Ok(mut child) = Command::new(&self.program)
            .args([
                "--app-name=emukeep",
                "--icon=system-software-update",
                &format!("--urgency={urgency}"),
                title,
                body,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        let began = Instant::now();
        while began.elapsed() < self.wait {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(POLL);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Whether `notify-send` is on `PATH`; the reason when it is not.
pub fn notify_send_available() -> Result<(), String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("notify-send"))
        .any(|candidate| candidate.is_file())
        .then_some(())
        .ok_or_else(|| "notify-send is not on PATH".to_owned())
}

/// What polkit answers for an update of a system Flatpak from this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolkitAnswer {
    /// Allowed with no prompt: an active local session, or a process of that user while their
    /// session is active.
    Authorised,
    /// Allowed only after a password, which an unattended update cannot give.
    NeedsPassword,
    /// Not allowed.
    Refused,
}

/// Asks `pkcheck` (the program at `program`) whether this process may run
/// `org.freedesktop.Flatpak.app-update` without a prompt. It changes nothing.
pub fn polkit_context(program: &Path) -> Result<PolkitAnswer, String> {
    let output = Command::new(program)
        .args([
            "--action-id",
            "org.freedesktop.Flatpak.app-update",
            "--process",
            &std::process::id().to_string(),
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("{} cannot be run: {err}", program.display()))?;
    match output.status.code() {
        Some(0) => Ok(PolkitAnswer::Authorised),
        Some(2) => Ok(PolkitAnswer::NeedsPassword),
        Some(1 | 3) => Ok(PolkitAnswer::Refused),
        _ => Err(format!(
            "{} could not tell: {}",
            program.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}
