use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, kill_process_group};

use crate::capped;
use crate::procs::tree_pids;
use crate::update::ports::{Display, Exit, Launch, Launcher, Running};
use crate::x11::{SystemWindows, Windows as _};

const START_WAIT: Duration = Duration::from_secs(15);
const HELPER_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
const WRAPPER: &str = "printf '%s\\n%s\\n' \"$$\" \"${DISPLAY-}\" > \"$EMUKEEP_CONTROL\"; unset EMUKEEP_CONTROL; exec \"$@\"";

pub struct SystemLauncher {
    proc_root: PathBuf,
    noun: &'static str,
}

impl SystemLauncher {
    pub fn new() -> Self {
        Self {
            proc_root: PathBuf::from("/proc"),
            noun: "the build",
        }
    }

    #[must_use]
    pub fn naming(self, noun: &'static str) -> Self {
        Self { noun, ..self }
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
            .map_err(|err| format!("{} cannot be started: {err}", self.noun))?;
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
                    "{} ended ({status}) before it started: is gamescope's headless backend working?",
                    self.noun
                ));
            }
            if began.elapsed() >= START_WAIT {
                kill_group(child.id());
                let _ = child.kill();
                #[expect(
                    clippy::disallowed_methods,
                    reason = "the child and its group were just sent SIGKILL, so this only reaps it"
                )]
                let _ = child.wait();
                return Err(format!(
                    "{} did not start within 15 s and was killed",
                    self.noun
                ));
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
        let command = launch.args[at + 1..]
            .iter()
            .position(|arg| !is_assignment(arg))
            .map_or(launch.args.len(), |offset| at + 1 + offset);
        names
            .iter()
            .map(|name| {
                let mut args: Vec<String> = launch.args[..command].to_vec();
                args.push("printenv".to_owned());
                args.push((*name).to_owned());
                let (code, out) =
                    run_capped(Command::new(&launch.program).args(&args), HELPER_WAIT)?;
                match code {
                    Some(0) => Ok(Some(out.trim().to_owned()).filter(|value| !value.is_empty())),
                    Some(1) => Ok(None),
                    _ => Err(format!(
                        "the sandbox could not be asked for {name}: flatpak ended with {}",
                        code.map_or("a signal".to_owned(), |code| format!("code {code}"))
                    )),
                }
            })
            .collect()
    }
}

fn is_assignment(arg: &str) -> bool {
    arg.split_once('=').is_some_and(|(name, _)| {
        name.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn run_capped(command: &mut Command, limit: Duration) -> Result<(Option<i32>, String), String> {
    let output = capped::output(command, limit).map_err(|err| {
        let program = command.get_program();
        if err.kind() == io::ErrorKind::TimedOut {
            format!("{program:?}: {err}")
        } else {
            format!("{program:?} cannot be run: {err}")
        }
    })?;
    let text = String::from_utf8(output.stdout)
        .map_err(|err| format!("{:?}'s output cannot be read: {err}", command.get_program()))?;
    Ok((output.status.code(), text))
}

struct Build {
    child: Child,
    pid: u32,
    display: String,
    flatpak_app: Option<String>,
    proc_root: PathBuf,
    sandbox_child: Option<u32>,
    ended: Option<Exit>,
}

impl Build {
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

    fn find_instance(&self) -> Option<u32> {
        let app = self.flatpak_app.as_deref()?;
        let listing = match run_capped(
            Command::new("flatpak").args(["ps", "--columns=instance,pid,child-pid,application"]),
            HELPER_WAIT,
        ) {
            Ok((Some(0), listing)) => listing,
            _ => return None,
        };
        let ours = tree_pids(&self.proc_root, self.pid);
        parse_ps(&listing, app)
            .into_iter()
            .find(|(pid, _)| ours.contains(pid))
            .map(|(_, child)| child)
    }

    fn emulator_pids(&mut self) -> BTreeSet<u32> {
        if self.flatpak_app.is_none() {
            return self.pids();
        }
        if self.sandbox_child.is_none() {
            self.sandbox_child = self.find_instance();
        }
        match self.sandbox_child {
            Some(root) => below(&self.proc_root, root),
            None => BTreeSet::new(),
        }
    }

    fn signal(&mut self, signal: Signal) {
        let pids = if signal == Signal::TERM {
            self.emulator_pids()
        } else {
            self.pids()
        };
        for pid in pids {
            if let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) {
                let _ = kill_process(pid, signal);
            }
        }
    }
}

pub fn below(proc_root: &std::path::Path, root: u32) -> BTreeSet<u32> {
    let mut pids = tree_pids(proc_root, root);
    pids.remove(&root);
    pids
}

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
        let _ = self.child.kill();
        #[expect(
            clippy::disallowed_methods,
            reason = "the child and its group were just sent SIGKILL, so this only reaps it"
        )]
        let _ = self.child.wait();
        self.ended = Some(Exit { code: None });
    }
}

impl Drop for Build {
    fn drop(&mut self) {
        if self.ended.is_none() && matches!(self.child.try_wait(), Ok(None)) {
            self.signal(Signal::KILL);
            kill_group(self.child.id());
            let _ = self.child.kill();
            #[expect(
                clippy::disallowed_methods,
                reason = "the child and its group were just sent SIGKILL, so this only reaps it"
            )]
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::{below, parse_ps, run_capped};

    #[test]
    fn a_helper_that_leaves_something_holding_its_output_is_given_up_on() {
        let began = Instant::now();

        let why = run_capped(
            Command::new("sh").args(["-c", "sleep 5 &"]),
            Duration::from_millis(100),
        )
        .expect_err("a timeout");

        assert!(why.contains("after 100ms"), "{why}");
        assert!(began.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn the_emulator_of_a_sandbox_is_what_runs_under_its_child_pid_and_never_that_pid() {
        let proc_root = tempfile::tempdir().expect("dir");
        for (pid, parent) in [(4400, 4321), (4401, 4400), (4402, 4401), (5000, 1)] {
            let dir = proc_root.path().join(pid.to_string());
            std::fs::create_dir_all(&dir).expect("mkdir");
            std::fs::write(
                dir.join("stat"),
                format!("{pid} (p) S {parent} {pid} 1 0 -1\n"),
            )
            .expect("stat");
            std::fs::write(dir.join("status"), format!("Name:\tp\nNSpid:\t{pid}\n"))
                .expect("status");
        }

        assert_eq!(
            below(proc_root.path(), 4400)
                .into_iter()
                .collect::<Vec<_>>(),
            vec![4401, 4402]
        );
    }

    #[test]
    fn the_instance_of_an_app_is_found_by_its_application_column() {
        let listing = "123456\t4321\t4400\torg.azahar_emu.Azahar\n99\t5\t6\torg.other.App\n";
        assert_eq!(
            parse_ps(listing, "org.azahar_emu.Azahar"),
            vec![(4321, 4400)]
        );
    }
}
