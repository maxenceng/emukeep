use crate::judge::matches;
use std::path::Path;

use emukeep_core::controllers::ConnectedPad;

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
    PlugKey,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub file: &'static str,
    pub table: String,
    pub line: String,
}

#[derive(Debug, Clone)]
pub struct Expected {
    pub when: Vec<&'static str>,
    pub pads: usize,
    pub file: String,
    pub key: String,
    pub want: Option<Vec<String>>,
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
    pub requires: Vec<&'static str>,
    pub lines: Vec<Line>,
    pub owns: Vec<(String, String)>,
    pub undone: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Refusal {
    pub name: &'static str,
    pub needs: Vec<&'static str>,
    pub without: Vec<&'static str>,
    pub lines: Vec<Line>,
    pub says: &'static str,
}

#[derive(Clone)]
pub struct Target {
    pub name: &'static str,
    pub home: &'static str,
    pub setup: fn(&Path),
    pub base: Vec<Line>,
    pub files: Vec<(&'static str, &'static str)>,
    pub kinds: Vec<Kind>,
    pub expected: Vec<Expected>,
    pub refusals: Vec<Refusal>,
    pub kept: Vec<(&'static str, &'static str, &'static str)>,
    pub pad: fn(usize) -> ConnectedPad,
    pub docked: bool,
}

type Table<'a> = (&'a str, Vec<&'a str>);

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

    pub fn combinations(&self) -> Vec<Set> {
        (0..1_u32 << self.kinds.len())
            .filter(|set| self.closure(*set) == *set)
            .collect()
    }

    pub fn undoes(&self, taken_out: Set, at: &(String, String)) -> bool {
        self.kinds
            .iter()
            .enumerate()
            .filter(|(bit, _)| taken_out & (1 << bit) != 0)
            .flat_map(|(_, kind)| &kind.undone)
            .any(|(file, key)| matches(file, &at.0) && matches(key, &at.1))
    }

    pub fn names(&self, set: Set) -> Vec<&'static str> {
        self.kinds
            .iter()
            .enumerate()
            .filter(|(at, _)| set & (1 << at) != 0)
            .map(|(_, kind)| kind.name)
            .collect()
    }

    pub fn takes_pads(&self, set: Set) -> bool {
        self.names(set).iter().any(|name| {
            let tags = &self.kinds[self.index(name)].tags;
            tags.contains(&Tag::Layout) || tags.contains(&Tag::Hotkeys)
        })
    }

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
