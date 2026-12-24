//! The real `flatpak` and `ostree`. Every call is capped, so a Flathub that does not answer, or a
//! pull that never ends, is a failure of the probe and not a hang, and every call can be stopped by
//! Ctrl-C or SIGTERM: the program runs in a process group of its own, which is killed whole.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

use crate::adapters::Installation;
use crate::update::flatpak::{Flatpak, Lookup, Remote};

/// How long each kind of call is given before it is stopped.
#[derive(Debug, Clone, Copy)]
pub struct Waits {
    /// Asking the remote or the installation: Flathub answered in 1 to 2 s when measured.
    pub ask: Duration,
    /// Pulling a commit: an app's commit is tens of MB, and a pull is a delta against the commit
    /// the installation has.
    pub pull: Duration,
    /// Installing a runtime, which is hundreds of MB.
    pub install: Duration,
    /// Checking a commit out, which took 0.2 s for 61 MB.
    pub checkout: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            ask: Duration::from_secs(30),
            pull: Duration::from_secs(10 * 60),
            install: Duration::from_secs(30 * 60),
            checkout: Duration::from_secs(2 * 60),
        }
    }
}

const POLL: Duration = Duration::from_millis(20);

/// The machine's `flatpak` and `ostree`.
pub struct SystemFlatpak<'a> {
    flatpak: PathBuf,
    ostree: PathBuf,
    waits: Waits,
    /// Whether the user asked emukeep to stop.
    interrupted: &'a dyn Fn() -> bool,
}

impl<'a> SystemFlatpak<'a> {
    pub fn new(interrupted: &'a dyn Fn() -> bool) -> Self {
        Self::at("flatpak", "ostree", Waits::default(), interrupted)
    }

    /// With the programs at `flatpak` and `ostree` and each call given `waits`.
    pub fn at(
        flatpak: impl Into<PathBuf>,
        ostree: impl Into<PathBuf>,
        waits: Waits,
        interrupted: &'a dyn Fn() -> bool,
    ) -> Self {
        Self {
            flatpak: flatpak.into(),
            ostree: ostree.into(),
            waits,
            interrupted,
        }
    }

    /// Runs `program` and gives what it printed; why it failed, with what it said, when it did
    /// not end well within `wait`. The language is C, so what is read does not depend on the
    /// user's locale (sizes are `22.1 MB` and not `22,1 MB`).
    fn run<S: AsRef<OsStr>>(
        &self,
        program: &Path,
        args: &[S],
        wait: Duration,
    ) -> Result<String, String> {
        let name = program.file_name().map_or_else(
            || "program".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let mut out = tempfile::tempfile().map_err(|err| format!("no temp file: {err}"))?;
        let mut err = tempfile::tempfile().map_err(|err| format!("no temp file: {err}"))?;
        let mut child = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::from(out.try_clone().map_err(|err| err.to_string())?))
            .stderr(Stdio::from(err.try_clone().map_err(|err| err.to_string())?))
            .process_group(0)
            .spawn()
            .map_err(|why| format!("{name} cannot be run: {why}"))?;
        let began = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(why) => return Err(format!("{name} cannot be waited for: {why}")),
            }
            let stop = if (self.interrupted)() {
                Some("was interrupted".to_owned())
            } else if began.elapsed() >= wait {
                Some(format!("did not finish within {} s", wait.as_secs()))
            } else {
                None
            };
            if let Some(why) = stop {
                if let Some(pid) = Pid::from_raw(child.id().cast_signed()) {
                    let _ = kill_process_group(pid, Signal::KILL);
                }
                let _ = child.wait();
                return Err(format!("{name} {why} and was stopped"));
            }
            std::thread::sleep(POLL);
        };
        let said = |file: &mut File| {
            let mut text = String::new();
            let _ = file.seek(SeekFrom::Start(0));
            let _ = file.read_to_string(&mut text);
            text
        };
        if status.success() {
            Ok(said(&mut out))
        } else {
            let mut why = said(&mut err);
            if why.trim().is_empty() {
                why = said(&mut out);
            }
            Err(format!(
                "{name} ended with {}: {}",
                status
                    .code()
                    .map_or("a signal".to_owned(), |code| format!("code {code}")),
                why.trim()
            ))
        }
    }

    fn flatpak<S: AsRef<OsStr>>(&self, args: &[S], wait: Duration) -> Result<String, String> {
        self.run(&self.flatpak, args, wait)
    }
}

impl Flatpak for SystemFlatpak<'_> {
    fn branches(
        &self,
        installation: Installation,
        remote: &str,
        app_id: &str,
    ) -> Result<Vec<String>, String> {
        let listing = self.flatpak(
            &[
                "remote-ls",
                installation.flag(),
                remote,
                "--app",
                "--columns=application,branch",
            ],
            self.waits.ask,
        )?;
        Ok(branches_of(&listing, app_id))
    }

    fn remote_info(
        &self,
        installation: Installation,
        remote: &str,
        app_ref: &str,
        commit: Option<&str>,
    ) -> Result<Remote, Lookup> {
        let mut args = vec![
            "remote-info".to_owned(),
            installation.flag().to_owned(),
            remote.to_owned(),
            app_ref.to_owned(),
        ];
        args.extend(commit.map(|commit| format!("--commit={commit}")));
        let info = self.flatpak(&args, self.waits.ask).map_err(|why| {
            if is_missing(&why) {
                Lookup::Missing(why)
            } else {
                Lookup::Failed(why)
            }
        })?;
        remote_of(&info).ok_or_else(|| Lookup::Failed("remote-info named no commit".to_owned()))
    }

    fn runtime_download(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<u64, String> {
        let info = self.flatpak(
            &[
                "remote-info",
                installation.flag(),
                remote,
                &format!("runtime/{runtime}"),
            ],
            self.waits.ask,
        )?;
        field(&info, "Download Size")
            .and_then(parse_size)
            .ok_or_else(|| format!("remote-info says no download size for {runtime}"))
    }

    fn has_runtime(&self, runtime: &str) -> Result<bool, String> {
        match self.flatpak(&["info", &format!("runtime/{runtime}")], self.waits.ask) {
            Ok(_) => Ok(true),
            // `flatpak info` ends with 1 and says it is not installed.
            Err(why) if why.contains("not installed") => Ok(false),
            Err(why) => Err(why),
        }
    }

    fn pull(&self, installation: Installation, app_ref: &str, commit: &str) -> Result<(), String> {
        self.flatpak(
            &[
                "update",
                installation.flag(),
                "--noninteractive",
                "--no-deploy",
                &format!("--commit={commit}"),
                app_ref,
            ],
            self.waits.pull,
        )
        .map(drop)
    }

    fn deploy(
        &self,
        installation: Installation,
        app_ref: &str,
        commit: &str,
    ) -> Result<(), String> {
        self.flatpak(
            &[
                "update",
                installation.flag(),
                "--noninteractive",
                "--assumeyes",
                &format!("--commit={commit}"),
                app_ref,
            ],
            self.waits.pull,
        )
        .map(drop)
    }

    fn install_runtime(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<(), String> {
        self.flatpak(
            &[
                "install",
                "--noninteractive",
                installation.flag(),
                remote,
                &format!("runtime/{runtime}"),
            ],
            self.waits.install,
        )
        .map(drop)
    }

    fn checkout(&self, repo: &Path, commit: &str, to: &Path) -> Result<(), String> {
        self.run(
            &self.ostree,
            &[
                format!("--repo={}", repo.display()),
                "checkout".to_owned(),
                "-U".to_owned(),
                commit.to_owned(),
                to.display().to_string(),
            ],
            self.waits.checkout,
        )
        .map(drop)
    }
}

/// The branches `app_id` has in a `remote-ls` listing of `application<TAB>branch` lines.
fn branches_of(listing: &str, app_id: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| {
            let (id, branch) = line.split_once('\t')?;
            (id.trim() == app_id).then(|| branch.trim().to_owned())
        })
        .collect()
}

/// Whether `flatpak` failed because the remote has no such commit or ref, as against failing to
/// ask it. Flatpak 1.18 says `Server returned status 404` for a commit Flathub does not have and
/// `No such ref` for a ref; older ones `Can't find ref`. The status is matched whole: what Flatpak
/// says when Flathub cannot be reached names the commit's URL, whose digits may hold `404`.
fn is_missing(why: &str) -> bool {
    why.contains("status 404") || why.contains("No such ref") || why.contains("Can't find ref")
}

/// The value of the `name:` line of a `remote-info` text.
fn field<'t>(info: &'t str, name: &str) -> Option<&'t str> {
    info.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == name).then(|| value.trim())
    })
}

/// The commit and runtime a `remote-info` text names.
fn remote_of(info: &str) -> Option<Remote> {
    Some(Remote {
        commit: field(info, "Commit")?.to_owned(),
        runtime: field(info, "Runtime").map(str::to_owned),
    })
}

/// The bytes of a size as Flatpak writes it: `512 bytes`, `22.1 MB`, `1.1 GB`.
fn parse_size(text: &str) -> Option<u64> {
    let (number, unit) = text.trim().split_once(' ')?;
    let number: f64 = number.parse().ok()?;
    let scale = match unit {
        "bytes" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((number * scale).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "Dolphin Emulator\n\n            ID: org.DolphinEmu.dolphin-emu\n Download Size: 22.1 MB\n       Runtime: org.kde.Platform/x86_64/6.11\n           Sdk: org.kde.Sdk/x86_64/6.11\n\n        Commit: 27b6ccc\n        Parent: d9d4e09\n";

    #[test]
    fn a_remote_info_text_names_its_commit_and_its_runtime() {
        assert_eq!(
            remote_of(INFO),
            Some(Remote {
                commit: "27b6ccc".to_owned(),
                runtime: Some("org.kde.Platform/x86_64/6.11".to_owned()),
            })
        );
        assert_eq!(remote_of("no commit here"), None);
    }

    #[test]
    fn only_a_missing_commit_or_ref_is_missing_and_not_a_url_holding_404() {
        assert!(is_missing("error: Server returned status 404"));
        assert!(is_missing(
            "error: No such ref 'app/org.DolphinEmu.dolphin-emu/x86_64/nosuch' in remote flathub"
        ));
        let pin = format!("ab404{}", "0".repeat(59));
        assert!(!is_missing(&format!(
            "error: While fetching https://dl.flathub.org/repo/objects/{}/{}.commit: Could not resolve hostname",
            &pin[..2],
            &pin[2..]
        )));
    }

    #[test]
    fn sizes_are_read_as_flatpak_writes_them() {
        assert_eq!(parse_size("413.3 MB"), Some(413_300_000));
        assert_eq!(parse_size("1.1 GB"), Some(1_100_000_000));
        assert_eq!(parse_size("512 bytes"), Some(512));
        assert_eq!(parse_size("22,1 MB"), None);
    }

    #[test]
    fn the_branches_of_an_app_are_the_second_column_of_its_lines() {
        let listing = "org.DolphinEmu.dolphin-emu\tstable\norg.DolphinEmu.dolphin-emu\tbeta\norg.kde.dolphin\tstable\n";

        assert_eq!(
            branches_of(listing, "org.DolphinEmu.dolphin-emu"),
            ["stable", "beta"]
        );
    }
}
