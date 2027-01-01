use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::game::{
    Entries, GameEntries, GameMatch, Invocation, StartCommand, invocation, match_game,
};
use super::hook::{HOOK_TIMEOUT, HookEnd, Hooks};
use super::log::{Level, Log};

pub const SANDBOX_LISTING_ENDS: Duration = Duration::from_millis(600);

pub struct Request<'a> {
    pub emulator: &'a str,
    pub args: &'a [String],
    pub home: &'a Path,
    pub began: Instant,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetEntries {
    pub emulator: Entries,
    pub games: Vec<GameEntries>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Running {
    Yes,
    #[default]
    No,
    CannotTell,
}

pub trait Steps {
    fn running(&self) -> Running;
    fn start(&self) -> Result<StartCommand, String>;
    fn missing_checks(&self) -> Option<String>;
    fn apply(&self) -> Result<Vec<String>, String>;
    fn drift_blocked(&self) -> Option<String>;
    fn drift_fix(&self) -> Result<Vec<String>, String>;
    fn entries(&self) -> Result<TargetEntries, String>;
    fn native_game(&self, rom: Option<&Path>, args: &[String]) -> Result<Option<String>, String>;
    fn quit_combo(&self) -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Refused(String),
    Start(Launching),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Launching {
    pub invocation: Invocation,
    pub parent: bool,
}

pub fn prepare(
    request: &Request<'_>,
    steps: &dyn Steps,
    hooks: &dyn Hooks,
    log: &mut Log,
) -> Decision {
    log.note(
        Level::Step,
        format!("launch {} {}", request.emulator, request.args.join(" ")).trim_end(),
    );
    match steps.running() {
        Running::Yes => {
            let reason = format!(
                "{} runs: it rewrites its config when it exits, so it is not launched again",
                request.emulator
            );
            log.note(Level::Failure, &format!("refused: {reason}"));
            return Decision::Refused(reason);
        }
        Running::CannotTell => log.note(
            Level::Warning,
            &format!(
                "whether {} runs cannot be told: it is launched anyway",
                request.emulator
            ),
        ),
        Running::No => {}
    }
    let start = match steps.start() {
        Ok(start) => start,
        Err(reason) => {
            log.note(Level::Failure, &format!("refused: {reason}"));
            return Decision::Refused(reason);
        }
    };
    if let Some(missing) = steps.missing_checks() {
        log.note(
            Level::Warning,
            &format!(
                "a check of launch is missing, so the steps that need it are skipped: {missing}"
            ),
        );
    }
    report(log, "apply", steps.apply());
    match steps.drift_blocked() {
        Some(reason) => log.note(Level::Warning, &format!("no drift fix: {reason}")),
        None => report(log, "drift fix", steps.drift_fix()),
    }
    let rom = rom_of(request.args);
    let configured = steps.entries().unwrap_or_else(|reason| {
        log.note(
            Level::Failure,
            &format!("launch entries: {reason}: starting without them"),
        );
        TargetEntries::default()
    });
    let native = match steps.native_game(rom.as_deref(), request.args) {
        Ok(id) => id,
        Err(reason) => {
            log.note(Level::Failure, &format!("game id: {reason}"));
            None
        }
    };
    let game = match match_game(
        native.as_deref(),
        rom.as_deref(),
        &configured.games,
        request.home,
    ) {
        GameMatch::One(game) => {
            log.note(Level::Step, &format!("game {}", game.id));
            Some(&game.entries)
        }
        GameMatch::Nothing => None,
        GameMatch::Ambiguous(ids) => {
            log.note(
                Level::Warning,
                &format!(
                    "the ROM matches more than one game ({}): none of their launch entries is used",
                    ids.join(", ")
                ),
            );
            None
        }
    };
    let layers: Vec<&Entries> = std::iter::once(&configured.emulator).chain(game).collect();
    let env = [
        (
            "EMUKEEP_ROM".to_owned(),
            rom.as_deref()
                .map(|rom| rom.display().to_string())
                .unwrap_or_default(),
        ),
        ("EMUKEEP_EMULATOR".to_owned(), request.emulator.to_owned()),
    ];
    for command in layers.iter().filter_map(|layer| layer.before.as_ref()) {
        run_hook(hooks, command, &env, log);
    }
    let invocation = invocation(&start, &layers, request.args);
    log.note(
        Level::Step,
        &format!(
            "ready to start after {} ms: {} {}",
            request.began.elapsed().as_millis(),
            invocation.program.display(),
            invocation.args.join(" ")
        ),
    );
    Decision::Start(Launching {
        invocation,
        parent: steps.quit_combo(),
    })
}

fn report(log: &mut Log, step: &str, result: Result<Vec<String>, String>) {
    match result {
        Ok(lines) => {
            for line in lines.iter().filter(|line| !line.trim().is_empty()) {
                log.note(Level::Step, &format!("{step}: {line}"));
            }
        }
        Err(reason) => log.note(Level::Failure, &format!("{step}: {reason}")),
    }
}

fn run_hook(hooks: &dyn Hooks, command: &[String], env: &[(String, String)], log: &mut Log) {
    let name = command.first().map_or("", String::as_str);
    match hooks.run(command, env, HOOK_TIMEOUT) {
        HookEnd::Exited(Some(0)) => log.note(Level::Step, &format!("hook {name} ran")),
        HookEnd::Exited(Some(code)) => log.note(
            Level::Failure,
            &format!("hook {name} exited with code {code}"),
        ),
        HookEnd::Exited(None) => {
            log.note(
                Level::Failure,
                &format!("hook {name} was ended by a signal"),
            );
        }
        HookEnd::TimedOut => log.note(
            Level::Failure,
            &format!("hook {name} timed out after {} s", HOOK_TIMEOUT.as_secs()),
        ),
        HookEnd::NotStarted(why) => {
            log.note(
                Level::Failure,
                &format!("hook {name} could not start: {why}"),
            );
        }
    }
}

pub fn rom_of(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .rev()
        .map(Path::new)
        .find(|path| path.is_file())
        .map(Path::to_owned)
}
