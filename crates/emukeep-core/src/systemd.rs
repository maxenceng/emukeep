use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::capped;

pub const MARKER: &str =
    "# Written by emukeep: `emukeep` replaces this file when it installs the unit again.";

const SYSTEMCTL_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub success: bool,
    pub text: String,
}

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

pub fn write_units(dir: &Path, units: &[(&str, String)]) -> Result<(), String> {
    for (name, _) in units {
        check_ours(&dir.join(name))?;
    }
    for (name, text) in units {
        write_unit(dir, name, text)?;
    }
    Ok(())
}

pub fn path_text(path: &Path) -> Result<String, String> {
    let text = path.to_string_lossy();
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

pub fn is_enabled(
    systemctl: &dyn Fn(&[&str]) -> Result<Answer, String>,
    unit: &str,
) -> Result<bool, String> {
    Ok(systemctl(&["--user", "is-enabled", unit])?.success)
}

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

pub struct SystemSystemctl {
    program: PathBuf,
    wait: Duration,
}

impl SystemSystemctl {
    pub fn new() -> Self {
        Self::at(Path::new("systemctl"))
    }

    pub fn at(program: &Path) -> Self {
        Self {
            program: program.to_owned(),
            wait: SYSTEMCTL_WAIT,
        }
    }

    #[must_use]
    pub fn waiting(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    pub fn run(&self, args: &[&str]) -> Result<Answer, String> {
        let output =
            capped::output(Command::new(&self.program).args(args), self.wait).map_err(|err| {
                if err.kind() == io::ErrorKind::TimedOut {
                    format!(
                        "systemctl {} did not answer in {} seconds",
                        args.join(" "),
                        self.wait.as_secs()
                    )
                } else {
                    format!("systemctl cannot be run: {err}")
                }
            })?;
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
