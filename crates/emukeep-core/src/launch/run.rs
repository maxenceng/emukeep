//! The steps of a launch, in order, and what each failure does.
//!
//! Only two things refuse a launch: the emulator already runs, and there is nothing to start.
//! Any other step that fails is logged and the emulator starts with what is on disk, since
//! a launch that cannot fix something must not stop the game being played.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::game::{
    Entries, GameEntries, GameMatch, Invocation, StartCommand, invocation, match_game,
};
use super::hook::{HOOK_TIMEOUT, HookEnd, Hooks};
use super::log::{Level, Log};

/// When, counted from the command's start, a pad listing inside a Flatpak's sandbox must have
/// ended: the work before the start is at most 1 s when pads are listed there. A listing still
/// running then is given up, logged, and costs only the steps that need the pads; the rest of the
/// second is for what follows, the host's libSDL3 tried in its place included. A real listing
/// took about 200 ms on a desktop, so this is about three times that.
pub const SANDBOX_LISTING_ENDS: Duration = Duration::from_millis(600);

/// What a launch was asked.
pub struct Request<'a> {
    /// The target, as the intent names it.
    pub emulator: &'a str,
    /// The arguments after `--`, which the emulator is given.
    pub args: &'a [String],
    /// Where `~` points in a ROM glob.
    pub home: &'a Path,
    /// When the command began, which the time budget is counted from.
    pub began: Instant,
}

/// The launch entries of the intent for one target: its own and its games'.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetEntries {
    pub emulator: Entries,
    pub games: Vec<GameEntries>,
}

/// Whether the target runs, as the list of processes tells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Running {
    Yes,
    #[default]
    No,
    /// The processes could not be listed. Not a refusal: `apply` will not write the target
    /// without being sure, and the emulator still starts.
    CannotTell,
}

/// What a launch needs of the rest of emukeep, which this context does not read: the composition
/// root answers each step from the contexts that own it. A step that fails says why, and the
/// launch goes on without it.
pub trait Steps {
    /// Whether the emulator runs, which refuses the launch.
    fn running(&self) -> Running;
    /// How the emulator is started; the reason when there is nothing to start.
    fn start(&self) -> Result<StartCommand, String>;
    /// What the checks of `launch` find missing. It is logged and stops nothing by itself: each
    /// step is judged by its own feature's checks, so a missing check costs only the steps that
    /// need it.
    fn missing_checks(&self) -> Option<String>;
    /// A full `apply` of the target with the display profile matched now, which also plans the
    /// layouts and the player order, gated by the checks of `apply`. What it did, line by line.
    fn apply(&self) -> Result<Vec<String>, String>;
    /// Why the target gets no drift fix: EmuDeck's AutoMap rewrites its pad bindings.
    fn drift_blocked(&self) -> Option<String>;
    /// The drift fix of the target's pad bindings, gated by the checks of `pads`. What it did,
    /// line by line.
    fn drift_fix(&self) -> Result<Vec<String>, String>;
    /// The launch entries of the target, or why the intent could not give them.
    fn entries(&self) -> Result<TargetEntries, String>;
    /// The native id of the game, read cheaply from the ROM or the arguments.
    fn native_game(&self, rom: Option<&Path>, args: &[String]) -> Result<Option<String>, String>;
    /// Whether the emulator has no controller quit hotkey, so the launch stays its parent and
    /// closes it on the quit combo.
    fn quit_combo(&self) -> bool;
}

/// What the launch does next.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Nothing is started, and why.
    Refused(String),
    Start(Launching),
}

/// The emulator to start.
#[derive(Debug, PartialEq, Eq)]
pub struct Launching {
    pub invocation: Invocation,
    /// Whether the launch stays the parent, with the quit combo, instead of handing over its
    /// process to the emulator.
    pub parent: bool,
}

/// Runs the steps before the emulator starts and says how to start it.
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

/// Logs what a step did, or that it failed.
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

/// The ROM of a launch: the last argument that names an existing file.
pub fn rom_of(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .rev()
        .map(Path::new)
        .find(|path| path.is_file())
        .map(Path::to_owned)
}
