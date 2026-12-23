//! Starting a probed build under gamescope's headless backend, and closing it.
//!
//! The build is started by a shell that writes its own pid and the `DISPLAY` it was given to a
//! file and then `exec`s the build, so the pid is the build's own, or the Flatpak client's, and
//! the display is the nested one windows are closed on. A Flatpak's emulator is not that pid: it
//! is a descendant of the `child-pid` `flatpak ps` lists, and only host pids are matched.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, kill_process_group};

use crate::procs::tree_pids;
use crate::update::ports::{Display, Exit, Launch, Launcher, Running};
use crate::x11::{SystemWindows, Windows as _};

/// How long the shell is given to say which pid it is.
const START_WAIT: Duration = Duration::from_secs(15);
/// How long a helper program (`flatpak ps`, a sandbox's `printenv`) is given.
const HELPER_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
/// What the shell writes, and then runs the build.
const WRAPPER: &str = "printf '%s\\n%s\\n' \"$$\" \"${DISPLAY-}\" > \"$EMUKEEP_CONTROL\"; unset EMUKEEP_CONTROL; exec \"$@\"";

/// Real processes.
pub struct SystemLauncher {
    proc_root: PathBuf,
}

impl SystemLauncher {
    pub fn new() -> Self {
        Self {
            proc_root: PathBuf::from("/proc"),
        }
    }
}

impl Default for SystemLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl Launcher for SystemLauncher {
    fn launch(&self, launch: &Launch) -> Result<Box<dyn Running>, String> {
        let control = tempfile::tempdir().map_err(|err| format!("no temp dir: {err}"))?;
        let file = control.path().join("started");
        let mut command = match launch.display {
            Display::Nested => {
                let mut command = Command::new("gamescope");
                command.args(["--backend", "headless", "-W", "1280", "-H", "720", "--"]);
                command.arg("/bin/sh");
                command
            }
            Display::None => Command::new("/bin/sh"),
        };
        command
            .args(["-c", WRAPPER, "sh"])
            .arg(&launch.program)
            .args(&launch.args)
            .current_dir(&launch.dir)
            .env("EMUKEEP_CONTROL", &file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        for name in &launch.unset {
            command.env_remove(name);
        }
        for (name, value) in &launch.env {
            command.env(name, value);
        }
        let mut child = command
            .spawn()
            .map_err(|err| format!("the build cannot be started: {err}"))?;
        let began = Instant::now();
        let (pid, display) = loop {
            if let Ok(text) = fs::read_to_string(&file)
                && let Some((pid, display)) = text.split_once('\n')
                && let Ok(pid) = pid.parse::<u32>()
            {
                break (pid, display.trim().to_owned());
            }
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!(
                    "the build ended ({status}) before it started: is gamescope's headless backend working?"
                ));
            }
            if began.elapsed() >= START_WAIT {
                kill_group(child.id());
                let _ = child.wait();
                return Err("the build did not start within 15 s and was killed".to_owned());
            }
            std::thread::sleep(POLL);
        };
        Ok(Box::new(Build {
            child,
            pid,
            display,
            flatpak_app: launch.flatpak_app.clone(),
            proc_root: self.proc_root.clone(),
            sandbox_child: None,
            ended: None,
        }))
    }

    fn sandbox_env(&self, launch: &Launch, names: &[&str]) -> Result<Vec<Option<String>>, String> {
        let Some(app) = &launch.flatpak_app else {
            return Err("only a Flatpak has a sandbox to ask".to_owned());
        };
        let at = launch
            .args
            .iter()
            .position(|arg| arg == app)
            .ok_or("the Flatpak command names no app")?;
        names
            .iter()
            .map(|name| {
                let mut args: Vec<String> = launch.args[..at].to_vec();
                args.push("--command=printenv".to_owned());
                args.push(app.clone());
                args.push((*name).to_owned());
                let out = run_capped(Command::new(&launch.program).args(&args))?;
                Ok(Some(out.trim().to_owned()).filter(|value| !value.is_empty()))
            })
            .collect()
    }
}

/// `command`'s output, or the reason it gave none within [`HELPER_WAIT`].
fn run_capped(command: &mut Command) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("{:?} cannot be run: {err}", command.get_program()))?;
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if began.elapsed() < HELPER_WAIT => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{:?} did not answer within {} s",
                    command.get_program(),
                    HELPER_WAIT.as_secs()
                ));
            }
        }
    }
    let mut text = String::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut out, &mut text);
    }
    Ok(text)
}

struct Build {
    child: Child,
    /// The shell's pid, which is the build's once the shell has `exec`ed it.
    pid: u32,
    display: String,
    flatpak_app: Option<String>,
    proc_root: PathBuf,
    /// The `child-pid` of the Flatpak instance, once `flatpak ps` lists it.
    sandbox_child: Option<u32>,
    ended: Option<Exit>,
}

impl Build {
    /// The host pids the build is: its own tree, or the Flatpak instance's.
    fn pids(&mut self) -> BTreeSet<u32> {
        if self.flatpak_app.is_some() {
            if self.sandbox_child.is_none() {
                self.sandbox_child = self.find_instance();
            }
            if let Some(root) = self.sandbox_child {
                return tree_pids(&self.proc_root, root);
            }
        }
        tree_pids(&self.proc_root, self.pid)
    }

    /// The `child-pid` of the instance of the app that this build started.
    fn find_instance(&self) -> Option<u32> {
        let app = self.flatpak_app.as_deref()?;
        let listing = run_capped(
            Command::new("flatpak").args(["ps", "--columns=instance,pid,child-pid,application"]),
        )
        .ok()?;
        let ours = tree_pids(&self.proc_root, self.pid);
        parse_ps(&listing, app)
            .into_iter()
            .find(|(pid, _)| ours.contains(pid))
            .map(|(_, child)| child)
    }

    fn signal(&mut self, signal: Signal) {
        for pid in self.pids() {
            if let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) {
                let _ = kill_process(pid, signal);
            }
        }
    }
}

/// The `(pid, child-pid)` of each listed instance of `app`.
pub fn parse_ps(listing: &str, app: &str) -> Vec<(u32, u32)> {
    listing
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [_, pid, child, application] = fields.as_slice() else {
                return None;
            };
            (*application == app).then_some((pid.parse().ok()?, child.parse().ok()?))
        })
        .collect()
}

fn kill_group(id: u32) {
    if let Some(pid) = i32::try_from(id).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
}

impl Running for Build {
    fn exit(&mut self) -> Option<Exit> {
        if self.ended.is_none()
            && let Ok(Some(status)) = self.child.try_wait()
        {
            self.ended = Some(Exit {
                code: status.code(),
            });
        }
        self.ended
    }

    fn window_up(&mut self) -> bool {
        if self.display.is_empty() {
            return false;
        }
        let pids = self.pids();
        SystemWindows::on_display(self.display.clone()).has_window(&pids)
    }

    fn close_window(&mut self) -> bool {
        if self.display.is_empty() {
            return false;
        }
        let pids = self.pids();
        SystemWindows::on_display(self.display.clone()).close(&pids)
    }

    fn terminate(&mut self) {
        self.signal(Signal::TERM);
    }

    fn kill(&mut self) {
        self.signal(Signal::KILL);
        kill_group(self.child.id());
        let _ = self.child.wait();
        self.ended = Some(Exit { code: None });
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        // A probe that ends in any way leaves nothing of the build running.
        if self.ended.is_none() && matches!(self.child.try_wait(), Ok(None)) {
            self.signal(Signal::KILL);
            kill_group(self.child.id());
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_ps;

    #[test]
    fn the_instance_of_an_app_is_found_by_its_application_column() {
        let listing = "123456\t4321\t4400\torg.azahar_emu.Azahar\n99\t5\t6\torg.other.App\n";
        assert_eq!(
            parse_ps(listing, "org.azahar_emu.Azahar"),
            vec![(4321, 4400)]
        );
    }
}
