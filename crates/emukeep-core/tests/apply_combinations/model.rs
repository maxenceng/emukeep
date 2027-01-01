//! What a target's table says: its kinds of settings, each an intent fragment with what must be
//! true in the files, and the combinations the intent forbids.

use std::path::Path;

use emukeep_core::controllers::ConnectedPad;

/// What a kind of setting is, which the completeness check asks each target for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tag {
    Native,
    Unset,
    GameNative,
    Display,
    Layout,
    GameLayout,
    Hotkeys,
    Place,
    Enable,
    GamePlace,
    GameEnable,
    /// A native entry on a plug key, which wins over a layout.
    PlugKey,
}

/// One line of the intent: the file of the intent dir, the table it is in (`""` for the top) and
/// the line, which is empty to declare the table alone.
#[derive(Debug, Clone)]
pub struct Line {
    pub file: &'static str,
    pub table: String,
    pub line: String,
}

/// A value that must be in a file after an apply of a combination that has all of `when`. Of the
/// expectations that hold for one key, the last listed says what it is: an override is written after
/// what it overrides.
#[derive(Debug, Clone)]
pub struct Expected {
    pub when: Vec<&'static str>,
    /// The number of pads it holds for; 0 for any.
    pub pads: usize,
    pub file: String,
    pub key: String,
    /// The value or values of the key; `None` for a key that must not be there.
    pub want: Option<Vec<String>>,
    /// Whether `want` is among the values of the key, which has others: a line of a list.
    pub among: bool,
}

impl Expected {
    pub fn holds(&self, found: Option<&Vec<String>>) -> bool {
        match (&self.want, found) {
            (Some(want), Some(found)) if self.among => {
                want.iter().all(|value| found.contains(value))
            }
            (want, found) => want.as_ref() == found,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Kind {
    pub name: &'static str,
    pub tags: Vec<Tag>,
    /// Kinds this one cannot be written without.
    pub requires: Vec<&'static str>,
    pub lines: Vec<Line>,
    /// The keys applying this kind may change, as `file` and `key` patterns where `*` is any text.
    pub owns: Vec<(String, String)>,
}

/// Lines that, added to a combination having `needs`, must refuse it and write nothing.
#[derive(Debug, Clone)]
pub struct Refusal {
    pub name: &'static str,
    pub needs: Vec<&'static str>,
    /// Kinds whose lines would clash with these as TOML.
    pub without: Vec<&'static str>,
    pub lines: Vec<Line>,
    /// What the refusal says.
    pub says: &'static str,
}

#[derive(Clone)]
pub struct Target {
    /// The target's name in the intent.
    pub name: &'static str,
    /// The fixture home.
    pub home: &'static str,
    /// What the fixture home lacks: an install, a file a kind needs.
    pub setup: fn(&Path),
    /// Lines every combination has.
    pub base: Vec<Line>,
    /// The files of the intent's `files/`.
    pub files: Vec<(&'static str, &'static str)>,
    pub kinds: Vec<Kind>,
    pub expected: Vec<Expected>,
    pub refusals: Vec<Refusal>,
    /// Values a layout leaves alone once a key holds them, as `file`, key and value: what an
    /// entry taken out of the intent leaves there stays.
    pub kept: Vec<(&'static str, &'static str, &'static str)>,
    /// The pad connected at a position, as the target's SDL lists it.
    pub pad: fn(usize) -> ConnectedPad,
    pub docked: bool,
}

/// A table of an intent file and its lines.
type Table<'a> = (&'a str, Vec<&'a str>);

/// The kinds of one combination, as a bit per kind of the target.
pub type Set = u32;

impl Target {
    pub fn keeps(&self, at: &(String, String), found: Option<&Vec<String>>) -> bool {
        self.kept.iter().any(|(file, key, value)| {
            (at.0.as_str(), at.1.as_str()) == (*file, *key)
                && found.is_some_and(|found| found == &[(*value).to_owned()])
        })
    }

    pub fn index(&self, name: &str) -> usize {
        self.kinds
            .iter()
            .position(|kind| kind.name == name)
            .unwrap_or_else(|| panic!("{} has no kind `{name}`", self.name))
    }

    pub fn has(&self, set: Set, name: &str) -> bool {
        set & (1 << self.index(name)) != 0
    }

    /// `set` with every kind its kinds require.
    pub fn closure(&self, mut set: Set) -> Set {
        for (at, kind) in self.kinds.iter().enumerate().rev() {
            if set & (1 << at) != 0 {
                for name in &kind.requires {
                    set |= 1 << self.index(name);
                }
            }
        }
        set
    }

    /// Every combination the intent can express, the empty one first.
    pub fn combinations(&self) -> Vec<Set> {
        (0..1_u32 << self.kinds.len())
            .filter(|set| self.closure(*set) == *set)
            .collect()
    }

    pub fn names(&self, set: Set) -> Vec<&'static str> {
        self.kinds
            .iter()
            .enumerate()
            .filter(|(at, _)| set & (1 << at) != 0)
            .map(|(_, kind)| kind.name)
            .collect()
    }

    /// Whether the combination is run with a second pad connected too.
    pub fn takes_pads(&self, set: Set) -> bool {
        self.names(set).iter().any(|name| {
            let tags = &self.kinds[self.index(name)].tags;
            tags.contains(&Tag::Layout) || tags.contains(&Tag::Hotkeys)
        })
    }

    /// The expectations that hold for `set`, one for each key, the last listed winning.
    pub fn expected_of(&self, set: Set, pads: usize) -> Vec<&Expected> {
        let mut found: Vec<&Expected> = Vec::new();
        for wanted in &self.expected {
            let holds = wanted.pads == 0 || wanted.pads == pads;
            if holds && wanted.when.iter().all(|name| self.has(set, name)) {
                found.retain(|old| (&old.file, &old.key) != (&wanted.file, &wanted.key));
                found.push(wanted);
            }
        }
        found
    }

    /// The intent dir's files for `set` and the lines of `more`: each file's path and text.
    pub fn intent(&self, set: Set, more: &[Line]) -> Vec<(String, String)> {
        let chosen = self
            .kinds
            .iter()
            .enumerate()
            .filter(|(at, _)| set & (1 << at) != 0)
            .flat_map(|(_, kind)| &kind.lines);
        let mut files: Vec<(&str, Vec<Table<'_>>)> = Vec::new();
        for line in self.base.iter().chain(chosen).chain(more) {
            let file = match files.iter().position(|(file, _)| *file == line.file) {
                Some(at) => at,
                None => {
                    files.push((line.file, vec![("", Vec::new())]));
                    files.len() - 1
                }
            };
            let tables = &mut files[file].1;
            let table = match tables.iter().position(|(table, _)| *table == line.table) {
                Some(at) => at,
                None => {
                    tables.push((&line.table, Vec::new()));
                    tables.len() - 1
                }
            };
            if !line.line.is_empty() && !tables[table].1.contains(&line.line.as_str()) {
                tables[table].1.push(&line.line);
            }
        }
        files
            .into_iter()
            .map(|(file, tables)| {
                let mut text = String::new();
                for (table, lines) in tables {
                    if !table.is_empty() {
                        text.push_str(&format!("[{table}]\n"));
                    }
                    for line in lines {
                        text.push_str(line);
                        text.push('\n');
                    }
                }
                (file.to_owned(), text)
            })
            .collect()
    }
}
