//! Turning an intent dir into an [`Intent`], or into every problem found.
//!
//! Each file is parsed with spans, walked into entries, and problems are collected rather than
//! returned early, so one run reports everything. A file with a TOML syntax error contributes its
//! syntax errors and nothing else, so the checks across files never report a ghost of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::catalog::TargetCatalog;
use super::model::{
    ContentRef, DiscGroup, DisplayProfile, GameLaunchEntries, HotkeyEntry, Intent, Layout,
    NativeEntry, Target, TargetKind, UpdateChannel,
};
use super::problem::{Place, Problem};

mod checks;
mod emulators;
mod fields;
mod generic;
mod import;
mod launch;
mod layouts;
mod multidisc;
mod shared;
mod update;

const SHARED_FILE: &str = "emukeep.toml";
const EMULATORS_DIR: &str = "emulators";
const FILES_DIR: &str = "files";

/// Loads the intent dir at `dir`. Either the whole intent, or every problem found in it.
pub fn load(dir: &Path, catalog: &dyn TargetCatalog) -> Result<Intent, Vec<Problem>> {
    let mut loader = Loader {
        dir,
        catalog,
        problems: Vec::new(),
        targets: BTreeMap::new(),
        broken_targets: BTreeSet::new(),
        broken_paths: BTreeSet::new(),
        entries: Vec::new(),
        profiles: Vec::new(),
        layouts: Vec::new(),
        hotkeys: None,
        players: Vec::new(),
        content: Vec::new(),
        game_launches: Vec::new(),
        updates: BTreeMap::new(),
        disc_groups: Vec::new(),
        watch: None,
        keep_old_updates: false,
        nsz: None,
        ps4_pkg_tool: None,
    };
    // Emulator files first: they declare the generic targets profiles may name.
    loader.load_emulators();
    loader.load_shared();
    loader.check_generic_files();
    loader.check_generic_content_dirs();
    loader.check_layout_renderers();
    loader.check_default_profile();
    loader.check_global_vs_profile();
    loader.check_native_vs_semantic();
    loader.check_mirrored_pairs();
    loader.check_native_vs_enabling();
    loader.check_presets_vs_profiles();
    loader.check_launch_games();

    if loader.problems.is_empty() {
        Ok(Intent {
            dir: dir.to_owned(),
            targets: loader.targets,
            entries: loader.entries,
            profiles: loader.profiles,
            layouts: loader.layouts,
            hotkeys: loader.hotkeys,
            players: loader.players,
            content: loader.content,
            game_launches: loader.game_launches,
            updates: loader.updates,
            disc_groups: loader.disc_groups,
            watch: loader.watch,
            keep_old_updates: loader.keep_old_updates,
            nsz: loader.nsz,
            ps4_pkg_tool: loader.ps4_pkg_tool,
        })
    } else {
        let mut problems = loader.problems;
        problems.sort_by(|a, b| a.at.cmp(&b.at));
        Err(problems)
    }
}

/// One file's text, to turn byte spans into line numbers.
struct Source {
    file: PathBuf,
    text: String,
}

impl Source {
    fn place(&self, span: std::ops::Range<usize>) -> Place {
        let end = span.start.min(self.text.len());
        Place {
            file: self.file.clone(),
            line: self.text.as_bytes()[..end]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
                + 1,
        }
    }

    fn top(&self) -> Place {
        Place {
            file: self.file.clone(),
            line: 1,
        }
    }
}

type Item<'a> = (
    &'a Spanned<std::borrow::Cow<'a, str>>,
    &'a Spanned<DeValue<'a>>,
);

struct Loader<'a> {
    dir: &'a Path,
    catalog: &'a dyn TargetCatalog,
    problems: Vec<Problem>,
    targets: BTreeMap<String, Target>,
    /// Emulator files that did not parse or were refused: other files naming them are not refused
    /// for it.
    broken_targets: BTreeSet<String>,
    /// Generic files declared in a refused [paths] entry: entries naming them are not refused for it.
    broken_paths: BTreeSet<(String, String)>,
    entries: Vec<NativeEntry>,
    profiles: Vec<DisplayProfile>,
    layouts: Vec<Layout>,
    hotkeys: Option<HotkeyEntry>,
    players: Vec<String>,
    content: Vec<ContentRef>,
    game_launches: Vec<GameLaunchEntries>,
    updates: BTreeMap<String, UpdateChannel>,
    disc_groups: Vec<DiscGroup>,
    watch: Option<BTreeMap<String, String>>,
    keep_old_updates: bool,
    nsz: Option<String>,
    ps4_pkg_tool: Option<String>,
}

impl Loader<'_> {
    fn problem(&mut self, at: Place, message: impl Into<String>) {
        self.problems.push(Problem {
            at,
            message: message.into(),
            also: None,
        });
    }

    /// Reads and parses one file. `None` if it could not be read or did not parse, with the
    /// problems already recorded.
    fn read(&mut self, file: PathBuf) -> Option<Source> {
        let source = match std::fs::read_to_string(self.dir.join(&file)) {
            Ok(text) => Source { file, text },
            Err(err) => {
                let at = Place { file, line: 1 };
                self.problem(at, format!("cannot be read: {err}"));
                return None;
            }
        };
        let (_, errors) = DeTable::parse_recoverable(&source.text);
        if errors.is_empty() {
            return Some(source);
        }
        for error in errors {
            let at = match error.span() {
                Some(span) => source.place(span),
                None => source.top(),
            };
            self.problem(at, format!("TOML syntax error: {}", error.message().trim()));
        }
        None
    }

    fn register(&mut self, target: &str, kind: TargetKind) {
        self.targets
            .entry(target.to_owned())
            .or_insert(Target::new(kind));
    }
}
