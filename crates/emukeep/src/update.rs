//! `check-update`: the arguments, the checks `doctor` runs for it, the candidate when `--candidate`
//! asks for one, and the probe, with the exit code its report gives: 0 every entry kept, 1 an entry
//! did not survive, 2 the probe could not tell, 3 nothing was probed.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::doctor::{self, FLATPAK_MINIMUM, Feature, Gate, Targets, UpdateTools};
use emukeep_core::intent::{Intent, TargetKind};
use emukeep_core::update::{
    self, Budget, Failure, Interrupt, Report, Settings, SystemClock, SystemHttp, SystemLauncher,
    SystemWatcher,
};

/// How long a probe runs before it is killed, when `--timeout` does not say.
pub const DEFAULT_TIMEOUT: u64 = 120;

/// What `check-update` was asked.
pub struct Args<'a> {
    pub emulator: &'a str,
    pub build: Option<&'a Path>,
    pub candidate: bool,
    pub json: bool,
    pub timeout: Duration,
}

/// What the machine has of the tools a probe needs, asked for real.
pub struct SystemTools {
    /// Whether the tools are really asked: a command that does not probe reads none of them.
    pub asked: bool,
}

const NOT_ASKED: &str = "not checked";

impl UpdateTools for SystemTools {
    fn gamescope(&self) -> Result<(), String> {
        if !self.asked {
            return Err(NOT_ASKED.to_owned());
        }
        update::gamescope_headless()
    }

    fn flatpak(&self) -> Result<Vec<u64>, String> {
        if !self.asked {
            return Err(NOT_ASKED.to_owned());
        }
        update::flatpak_version()
    }

    fn github(&self) -> Result<Budget, String> {
        if !self.asked {
            return Err(NOT_ASKED.to_owned());
        }
        update::budget(&SystemHttp, token().as_deref())
    }

    fn free_space(&self) -> Result<u64, String> {
        if !self.asked {
            return Err(NOT_ASKED.to_owned());
        }
        let mut at = cache_root().join("candidates");
        while !at.exists() {
            if !at.pop() {
                break;
            }
        }
        update::free_space(&at)
    }
}

fn token() -> Option<String> {
    std::env::var("GITHUB_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
}

/// `$XDG_CACHE_HOME/emukeep`, else `~/.cache/emukeep`.
fn cache_root() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    base.join("emukeep")
}

/// Runs `check-update` once the intent has loaded, and prints the report.
pub fn run(
    report: &doctor::Report,
    registry: &AdapterRegistry,
    home: &Path,
    args: &Args<'_>,
) -> ExitCode {
    print(&probe(report, registry, home, args), args.json)
}

/// Refuses arguments clap could not read (`after` is what followed `check-update`), with exit 3
/// and `why`, as JSON when `--json` was among them.
pub fn refuse_arguments(after: &[String], why: &str) -> ExitCode {
    let name = after
        .first()
        .filter(|arg| !arg.starts_with('-'))
        .map_or("", String::as_str);
    let json = after.iter().any(|arg| arg == "--json");
    let why = why.lines().next().unwrap_or(why).trim();
    let why = why.strip_prefix("error: ").unwrap_or(why);
    print(
        &Report::refused(name, format!("the arguments cannot be read: {why}")),
        json,
    )
}

fn print(outcome: &Report, json: bool) -> ExitCode {
    let out = if json { outcome.json() } else { outcome.text() };
    // A closed stdout still exits with the report's code.
    let _ = std::io::stdout().write_all(out.as_bytes());
    ExitCode::from(outcome.exit_code())
}

fn probe(
    report: &doctor::Report,
    registry: &AdapterRegistry,
    home: &Path,
    args: &Args<'_>,
) -> Report {
    let name = args.emulator;
    let refuse = |why: String| Report::refused(name, why);
    match (args.build, args.candidate) {
        (None, false) => {
            return refuse("name the build to probe: --build PATH or --candidate".to_owned());
        }
        (Some(_), true) => {
            return refuse(
                "--build and --candidate are two ways to name the build: give one".to_owned(),
            );
        }
        _ => {}
    }
    let intent = match report.gate(Feature::Update, Targets::One(name)) {
        Gate::Go { intent, .. } => intent,
        Gate::Stop { missing } => {
            return refuse(
                missing
                    .iter()
                    .map(|check| doctor::check_text(check).trim_end().to_owned())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
    };
    let Some(target) = intent.targets().get(name) else {
        return refuse(format!("the intent names no emulator {name}"));
    };
    match target.kind {
        TargetKind::Emulator => {}
        TargetKind::Frontend => {
            return refuse(format!("{name} is a frontend, which has no build to probe"));
        }
        TargetKind::Generic => {
            return refuse(format!(
                "{name} is a generic target: it has no adapter that knows how to probe a build"
            ));
        }
    }
    let Some(adapter) = registry.adapter(name, target) else {
        return refuse(format!("emukeep has no adapter for {name}"));
    };
    let mut tag = None;
    let (build, source) = match args.build {
        Some(path) => (path.to_owned(), "a build given with --build".to_owned()),
        None => match candidate(intent, name) {
            Ok(fetched) => {
                tag = Some(fetched.tag);
                (fetched.path, fetched.source)
            }
            Err(Failure::Refused(why)) => return refuse(why),
            Err(Failure::Unavailable(why)) => {
                return Report::inconclusive(name, format!("no candidate: {why}"));
            }
        },
    };
    let env = |name: &str| std::env::var_os(name);
    let scratch = cache_root().join("scratch");
    let flatpak = || match update::flatpak_version() {
        Ok(version) if version.as_slice() >= FLATPAK_MINIMUM.as_slice() => Ok(()),
        Ok(_) => Err(format!(
            "a Flatpak build needs Flatpak {} or newer",
            FLATPAK_MINIMUM.map(|n| n.to_string()).join(".")
        )),
        Err(why) => Err(why),
    };
    let interrupt = match Interrupt::catch() {
        Ok(interrupt) => interrupt,
        Err(why) => return Report::inconclusive(name, why),
    };
    let launcher = SystemLauncher::new();
    let clock = SystemClock::new();
    update::check(
        intent,
        adapter.as_ref(),
        &update::Request {
            target: name,
            build: &build,
            source: &source,
            release_tag: tag.as_deref(),
            timeout: args.timeout,
            home,
            env: &env,
            scratch: &scratch,
            flatpak: &flatpak,
        },
        &update::Ports {
            launcher: &launcher,
            watcher: &SystemWatcher,
            clock: &clock,
            interrupted: &|| interrupt.came(),
        },
    )
}

/// The candidate of the emulator's channel, fetched into the cache.
fn candidate(intent: &Intent, name: &str) -> Result<update::Fetched, Failure> {
    let cache = cache_root().join("candidates");
    let channel = intent.update_channel(name);
    let token = token();
    let free = |path: &Path| {
        let mut at = path.to_owned();
        while !at.exists() && at.pop() {}
        update::free_space(&at)
    };
    update::fetch(
        &Settings {
            emulator: name,
            channel: &channel,
            cache: &cache,
            token: token.as_deref(),
            free: &free,
        },
        &SystemHttp,
    )
}
