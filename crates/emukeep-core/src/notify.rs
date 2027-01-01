use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Normal,
    Critical,
}

pub trait Notify {
    fn notify(&self, urgency: Urgency, title: &str, body: &str);
}

const NOTIFY_WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);

pub struct SystemNotifier {
    program: PathBuf,
    wait: Duration,
    app: String,
    icon: String,
}

impl SystemNotifier {
    pub fn new() -> Self {
        Self::at(Path::new("notify-send"))
    }

    pub fn at(program: &Path) -> Self {
        Self {
            program: program.to_owned(),
            wait: NOTIFY_WAIT,
            app: "emukeep".to_owned(),
            icon: "system-software-update".to_owned(),
        }
    }

    #[must_use]
    pub fn named(mut self, app: &str, icon: &str) -> Self {
        app.clone_into(&mut self.app);
        icon.clone_into(&mut self.icon);
        self
    }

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
                &format!("--app-name={}", self.app),
                &format!("--icon={}", self.icon),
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
        #[expect(
            clippy::disallowed_methods,
            reason = "the child was just sent SIGKILL, so this only reaps it"
        )]
        let _ = child.wait();
    }
}

pub fn notify_send_available() -> Result<(), String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("notify-send"))
        .any(|candidate| candidate.is_file())
        .then_some(())
        .ok_or_else(|| "notify-send is not on PATH".to_owned())
}
