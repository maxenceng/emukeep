//! Each v1 target's table, and what the tables are written with.

mod azahar;
mod cemu;
mod dolphin;
mod duckstation;
mod eden;
mod emudeck;
mod esde;
mod generic;
mod pcsx2;
mod retroarch;
mod rpcs3;
mod ryubing;
mod shadps4;

use std::fs;
use std::path::Path;

use emukeep_core::controllers::ConnectedPad;

use crate::model::{Kind, Line, Probe, Refusal, Tag, Target};
use crate::support::layouts::ds4;

/// Every table, by the order of the README's rows.
pub fn all() -> Vec<Target> {
    vec![
        cemu::target(),
        eden::target(),
        dolphin::target(),
        retroarch::target(),
        azahar::target(),
        pcsx2::target(),
        duckstation::target(),
        ryubing::target(),
        rpcs3::target(),
        shadps4::target(),
        generic::ppsspp(),
        generic::primehack(),
        emudeck::target(),
        esde::target(),
    ]
}

pub fn line(file: &'static str, table: &str, text: &str) -> Line {
    Line {
        file,
        table: table.to_owned(),
        line: text.to_owned(),
    }
}

impl Kind {
    pub fn new(name: &'static str, tags: &[Tag]) -> Self {
        Self {
            name,
            tags: tags.to_vec(),
            requires: Vec::new(),
            lines: Vec::new(),
            owns: Vec::new(),
        }
    }

    /// The lines `lines` of the table `table` of the intent file `file`.
    pub fn with(mut self, file: &'static str, table: &str, lines: &[&str]) -> Self {
        if lines.is_empty() {
            self.lines.push(line(file, table, ""));
        }
        self.lines
            .extend(lines.iter().map(|text| line(file, table, text)));
        self
    }

    pub fn requires(mut self, name: &'static str) -> Self {
        self.requires.push(name);
        self
    }

    /// The keys of `file` the kind may change.
    pub fn owns(mut self, file: &str, keys: &[&str]) -> Self {
        self.owns
            .extend(keys.iter().map(|key| (file.to_owned(), (*key).to_owned())));
        self
    }
}

impl Refusal {
    pub fn new(
        name: &'static str,
        needs: &[&'static str],
        says: &'static str,
        lines: Vec<Line>,
    ) -> Self {
        Self {
            name,
            needs: needs.to_vec(),
            without: Vec::new(),
            lines,
            says,
        }
    }
}

impl Refusal {
    pub fn without(mut self, name: &'static str) -> Self {
        self.without.push(name);
        self
    }
}

impl Probe {
    /// The probe, holding only with `pads` pads connected.
    pub fn with_pads(mut self, pads: usize) -> Self {
        self.pads = pads;
        self
    }
}

/// With all of `when`, the key `key` of `file` holds `value`.
pub fn probe(when: &[&'static str], file: &str, key: &str, value: &str) -> Probe {
    Probe {
        when: when.to_vec(),
        pads: 0,
        file: file.to_owned(),
        key: key.to_owned(),
        want: Some(vec![value.to_owned()]),
    }
}

/// [`probe`] of a Qt config: the key, and its `\default` twin saying it is not the default.
pub fn qt(when: &[&'static str], file: &str, key: &str, value: &str) -> [Probe; 2] {
    [
        probe(when, file, key, value),
        probe(when, file, &format!("{key}\\default"), "false"),
    ]
}

/// With all of `when`, `file` has no key `key`.
pub fn gone(when: &[&'static str], file: &str, key: &str) -> Probe {
    Probe {
        when: when.to_vec(),
        pads: 0,
        file: file.to_owned(),
        key: key.to_owned(),
        want: None,
    }
}

/// With all of `when`, `file` is there.
pub fn there(when: &[&'static str], file: &str) -> Probe {
    Probe {
        when: when.to_vec(),
        pads: 0,
        file: file.to_owned(),
        key: String::new(),
        want: Some(Vec::new()),
    }
}

pub fn dualshock(order: usize) -> ConnectedPad {
    ds4(order)
}

pub fn no_setup(_: &Path) {}

/// Writes `text` to `relative` in the home.
pub fn put(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create a home folder");
    fs::write(path, text).expect("write a home file");
}

/// Writes the file `relative` of the home again with `from` replaced by `to`.
pub fn edit(home: &Path, relative: &str, from: &str, to: &str) {
    let text = fs::read_to_string(home.join(relative)).expect("read a home file");
    assert!(text.contains(from), "{relative} lacks {from:?}");
    put(home, relative, &text.replacen(from, to, 1));
}
