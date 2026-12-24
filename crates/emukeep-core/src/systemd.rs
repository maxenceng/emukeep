//! systemd user units, written and enabled for the commands that run on a schedule or a change
//! (`update --install-timer`, `import --install-watch`). Shared by every context that installs
//! one, and owned by none.
//!
//! A unit file emukeep writes starts with [`MARKER`]. A file of the same name without it was
//! written by someone else, and is never replaced.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The first line of every unit emukeep writes: the proof a unit is its own.
pub const MARKER: &str =
    "# Written by emukeep: `emukeep` replaces this file when it installs the unit again.";

/// How long `systemctl` is waited for: with no user manager it waits on D-Bus, and a run does not
/// wait with it.
const SYSTEMCTL_WAIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(20);

/// What `systemctl` said: whether it exited 0, and its words (what it wrote on stderr, else on
/// stdout).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub success: bool,
    pub text: String,
}

/// Writes the unit `name` into `dir` (`~/.config/systemd/user`) with `text` after the [`MARKER`].
/// Refused, leaving the file as it is, when a file of that name is there without the marker.
pub fn write_unit(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    let path = dir.join(name);
    check_ours(&path)?;
    fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let temp = path.with_extension("part");
    fs::write(&temp, format!("{MARKER}\n{text}"))
        .and_then(|()| fs::rename(&temp, &path))
        .map_err(|err| {
            let _ = fs::remove_file(&temp);
            format!("{}: {err}", path.display())
        })
}

/// Writes each of `units` (name and text) into `dir`. Every name is checked first, so a unit that
/// is not emukeep's leaves the others unwritten.
pub fn write_units(dir: &Path, units: &[(&str, String)]) -> Result<(), String> {
    for (name, _) in units {
        check_ours(&dir.join(name))?;
    }
    for (name, text) in units {
        write_unit(dir, name, text)?;
    }
    Ok(())
}

/// A path as a `PathChanged=` line holds it: refused when a unit file cannot hold it as it is.
pub fn path_text(path: &Path) -> Result<String, String> {
    let text = path.to_string_lossy();
    // systemd cuts the whitespace that ends a line, and a `\` there continues the line.
    let cut = text.ends_with(char::is_whitespace) || text.ends_with('\\');
    if cut || text.contains(['\n', '%']) {
        return Err(format!(
            "{} cannot be written into a unit file as it is: use a plain path",
            path.display()
        ));
    }
    Ok(text.into_owned())
}

fn check_ours(path: &Path) -> Result<(), String> {
    match fs::read_to_string(path) {
        Ok(existing) if !existing.starts_with(MARKER) => Err(format!(
            "{} was not written by emukeep and is left as it is: move it aside, or remove it, to install this unit",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

/// Reloads the user manager, then enables and starts each of `units`.
pub fn enable_now(
    systemctl: &dyn Fn(&[&str]) -> Result<Answer, String>,
    units: &[&str],
) -> Result<(), String> {
    let run = |args: &[&str]| {
        let answer = systemctl(args)?;
        if answer.success {
            Ok(())
        } else {
            Err(format!(
                "systemctl {} failed: {}",
                args.join(" "),
                answer.text
            ))
        }
    };
    run(&["--user", "daemon-reload"])?;
    for unit in units {
        run(&["--user", "enable", "--now", unit])?;
    }
    Ok(())
}

/// Whether the user manager has `unit` enabled. `Err` when `systemctl` cannot be run.
pub fn is_enabled(
    systemctl: &dyn Fn(&[&str]) -> Result<Answer, String>,
    unit: &str,
) -> Result<bool, String> {
    Ok(systemctl(&["--user", "is-enabled", unit])?.success)
}

/// The program of an `ExecStart=` line: quoted, and refused when a unit file cannot hold it as it
/// is (a `%` is a specifier there, a quote or a backslash would end the quoting).
pub fn exec_start(exe: &Path) -> Result<String, String> {
    let text = exe.to_string_lossy();
    if text.contains(['"', '\\', '\n', '%']) {
        return Err(format!(
            "{} cannot be written into a unit file as it is: move emukeep to a plain path",
            exe.display()
        ));
    }
    Ok(format!("\"{text}\""))
}

/// `systemctl`, run as a program of this machine.
pub struct SystemSystemctl {
    program: PathBuf,
    wait: Duration,
}

impl SystemSystemctl {
    /// `systemctl` from `PATH`.
    pub fn new() -> Self {
        Self::at(Path::new("systemctl"))
    }

    pub fn at(program: &Path) -> Self {
        Self {
            program: program.to_owned(),
            wait: SYSTEMCTL_WAIT,
        }
    }

    /// The same, giving `systemctl` up after `wait`.
    #[must_use]
    pub fn waiting(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    /// Runs it with `args`. `Err` when it cannot be run or does not answer in time.
    pub fn run(&self, args: &[&str]) -> Result<Answer, String> {
        let mut child = Command::new(&self.program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| format!("systemctl cannot be run: {err}"))?;
        let began = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if began.elapsed() < self.wait => std::thread::sleep(POLL),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "systemctl {} did not answer in {} seconds",
                        args.join(" "),
                        self.wait.as_secs()
                    ));
                }
                Err(err) => return Err(format!("systemctl cannot be waited for: {err}")),
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|err| format!("systemctl's answer cannot be read: {err}"))?;
        let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        let stderr = said(&output.stderr);
        Ok(Answer {
            success: output.status.success(),
            text: if stderr.is_empty() {
                said(&output.stdout)
            } else {
                stderr
            },
        })
    }
}

impl Default for SystemSystemctl {
    fn default() -> Self {
        Self::new()
    }
}
