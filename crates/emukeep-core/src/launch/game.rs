use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entries {
    pub env: BTreeMap<String, String>,
    pub args: Vec<String>,
    pub flatpak_env: BTreeMap<String, String>,
    pub before: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntries {
    pub id: String,
    pub rom: Option<String>,
    pub entries: Entries,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GameMatch<'a> {
    One(&'a GameEntries),
    Nothing,
    Ambiguous(Vec<String>),
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartCommand {
    Program { program: PathBuf, args: Vec<String> },
    Flatpak { app_id: String },
}

impl StartCommand {
    pub fn program(program: impl Into<PathBuf>) -> Self {
        Self::Program {
            program: program.into(),
            args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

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
