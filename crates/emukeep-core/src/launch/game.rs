//! Which game a launch starts, and what its entries add to the emulator's own.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What launching adds: the `[launch]` table of an emulator or of one game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entries {
    pub env: BTreeMap<String, String>,
    pub args: Vec<String>,
    pub flatpak_env: BTreeMap<String, String>,
    /// The pre-launch hook: a command and its arguments.
    pub before: Option<Vec<String>>,
}

/// One game's entries, with how its ROM is told when its id cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntries {
    pub id: String,
    /// A glob of the ROM's path, `/` or `~/` first.
    pub rom: Option<String>,
    pub entries: Entries,
}

/// The game a launch starts, among the ones that have entries.
#[derive(Debug, PartialEq, Eq)]
pub enum GameMatch<'a> {
    One(&'a GameEntries),
    /// No game has entries for this ROM: it gets none.
    Nothing,
    /// The ROM matches the globs of several games, whose ids are these; it gets none.
    Ambiguous(Vec<String>),
}

/// The game with entries that the launch starts: the one whose id is `native` (the adapter read
/// it from the ROM or the arguments), else the one whose ROM glob matches `rom`.
pub fn match_game<'a>(
    native: Option<&str>,
    rom: Option<&Path>,
    games: &'a [GameEntries],
    home: &Path,
) -> GameMatch<'a> {
    if let Some(game) = native.and_then(|id| games.iter().find(|game| game.id == id)) {
        return GameMatch::One(game);
    }
    let Some(rom) = rom.and_then(Path::to_str) else {
        return GameMatch::Nothing;
    };
    let mut matching = games.iter().filter(|game| {
        game.rom
            .as_deref()
            .is_some_and(|glob| glob_matches(glob, rom, home))
    });
    match (matching.next(), matching.next()) {
        (None, _) => GameMatch::Nothing,
        (Some(game), None) => GameMatch::One(game),
        (Some(first), Some(second)) => GameMatch::Ambiguous(
            [first, second]
                .into_iter()
                .chain(matching)
                .map(|game| game.id.clone())
                .collect(),
        ),
    }
}

/// Whether `path` is matched by `glob`, whole: `*` is any run of characters but `/`, `**` any
/// run, `?` one character but `/`, and a leading `~` is `home`. Nothing else is special.
pub fn glob_matches(glob: &str, path: &str, home: &Path) -> bool {
    let expanded = match glob.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", home.display()),
        None => glob.to_owned(),
    };
    let glob: Vec<char> = expanded.chars().collect();
    let path: Vec<char> = path.chars().collect();
    matches_from(&glob, &path)
}

fn matches_from(glob: &[char], path: &[char]) -> bool {
    match glob.split_first() {
        None => path.is_empty(),
        Some(('*', rest)) => {
            let (deep, rest) = match rest.split_first() {
                Some(('*', after)) => (true, after),
                _ => (false, rest),
            };
            (0..=path.len())
                .take_while(|&taken| deep || !path[..taken].contains(&'/'))
                .any(|taken| matches_from(rest, &path[taken..]))
        }
        Some(('?', rest)) => path
            .split_first()
            .is_some_and(|(ch, after)| *ch != '/' && matches_from(rest, after)),
        Some((ch, rest)) => path
            .split_first()
            .is_some_and(|(first, after)| first == ch && matches_from(rest, after)),
    }
}

/// How an install is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartCommand {
    /// A program and the arguments it always gets.
    Program { program: PathBuf, args: Vec<String> },
    /// `flatpak run <app_id>`.
    Flatpak { app_id: String },
}

impl StartCommand {
    /// A program with no arguments of its own.
    pub fn program(program: impl Into<PathBuf>) -> Self {
        Self::Program {
            program: program.into(),
            args: Vec::new(),
        }
    }
}

/// A command to run: the program, its arguments, and the variables set beside the ones it
/// inherits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// The command that starts `start` with each of `layers` (the emulator's entries, then the
/// game's) over the one before, and `given` last: the arguments after `--`.
///
/// Environment is set on the process; a Flatpak's sandbox does not see it, so its own variables
/// go in as `--env` before the app id, and only for a Flatpak.
pub fn invocation(start: &StartCommand, layers: &[&Entries], given: &[String]) -> Invocation {
    let merged = |pick: fn(&Entries) -> &BTreeMap<String, String>| -> BTreeMap<String, String> {
        layers
            .iter()
            .flat_map(|layer| pick(layer).iter())
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    };
    let extra: Vec<String> = layers
        .iter()
        .flat_map(|layer| layer.args.iter().cloned())
        .collect();
    let env: Vec<(String, String)> = merged(|entries| &entries.env).into_iter().collect();
    match start {
        StartCommand::Program { program, args } => Invocation {
            program: program.clone(),
            args: args
                .iter()
                .cloned()
                .chain(extra)
                .chain(given.iter().cloned())
                .collect(),
            env,
        },
        StartCommand::Flatpak { app_id } => Invocation {
            program: OsString::from("flatpak").into(),
            args: ["run".to_owned()]
                .into_iter()
                .chain(
                    merged(|entries| &entries.flatpak_env)
                        .into_iter()
                        .map(|(name, value)| format!("--env={name}={value}")),
                )
                .chain([app_id.clone()])
                .chain(extra)
                .chain(given.iter().cloned())
                .collect(),
            env,
        },
    }
}
