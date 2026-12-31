//! The real `flatpak` and `ostree`. Every call is capped, so a Flathub that does not answer, or a
//! pull that never ends, is a failure of the probe and not a hang, and every call can be stopped by
//! Ctrl-C or SIGTERM: the program runs in a process group of its own, which is killed whole.

mod read;

use std::ffi::OsStr;
use std::fs::File;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

use read::{apps_of, branches_of, field, is_missing, parse_size, remote_of};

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

/// Why a program gave no output.
enum Failed {
    /// There is no such program.
    Absent(String),
    /// It ran badly, or what it printed cannot be read.
    Said(String),
}

impl From<Failed> for String {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Absent(why) | Failed::Said(why) => why,
        }
    }
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self::Said(why)
    }
}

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
    ) -> Result<String, Failed> {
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
            .map_err(|why| {
                let said = format!("{name} cannot be run: {why}");
                if why.kind() == ErrorKind::NotFound {
                    Failed::Absent(said)
                } else {
                    Failed::Said(said)
                }
            })?;
        let began = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(why) => return Err(format!("{name} cannot be waited for: {why}").into()),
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
                let _ = child.kill();
                #[expect(
                    clippy::disallowed_methods,
                    reason = "the child and its group were just sent SIGKILL, so this only reaps it"
                )]
                let _ = child.wait();
                return Err(format!("{name} {why} and was stopped").into());
            }
            std::thread::sleep(POLL);
        };
        let read = |file: &mut File| {
            // Lossy, as a call that went well did so whatever it printed; what is read from the
            // text refuses the replacement character where it matters.
            let mut bytes = Vec::new();
            file.seek(SeekFrom::Start(0))
                .and_then(|_| file.read_to_end(&mut bytes))
                .map(|_| String::from_utf8_lossy(&bytes).into_owned())
        };
        if status.success() {
            read(&mut out)
                .map_err(|why| format!("what {name} printed cannot be read: {why}").into())
        } else {
            let mut why = read(&mut err).unwrap_or_default();
            if why.trim().is_empty() {
                why = read(&mut out).unwrap_or_default();
            }
            Err(format!(
                "{name} ended with {}: {}",
                status
                    .code()
                    .map_or("a signal".to_owned(), |code| format!("code {code}")),
                why.trim()
            )
            .into())
        }
    }

    fn flatpak<S: AsRef<OsStr>>(&self, args: &[S], wait: Duration) -> Result<String, Failed> {
        self.run(&self.flatpak, args, wait)
    }
}

impl Flatpak for SystemFlatpak<'_> {
    fn installed_apps(&self, installation: Installation) -> Result<Option<Vec<String>>, String> {
        let args = ["list", installation.flag(), "--app", "--columns=ref"];
        match self.flatpak(&args, self.waits.ask) {
            Ok(listing) => apps_of(&listing).map(Some),
            Err(Failed::Absent(_)) => Ok(None),
            Err(Failed::Said(why)) => Err(why),
        }
    }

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
            let why = String::from(why);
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
        match self
            .flatpak(&["info", &format!("runtime/{runtime}")], self.waits.ask)
            .map_err(String::from)
        {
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
        .map_err(String::from)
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
        .map_err(String::from)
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
        .map_err(String::from)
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
        .map_err(String::from)
    }
}
