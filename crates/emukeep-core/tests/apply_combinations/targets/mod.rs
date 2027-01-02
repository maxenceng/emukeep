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

use crate::model::{Expected, Kind, Line, Refusal, Tag, Target};
use crate::support::layouts::ds4;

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
            undone: Vec::new(),
        }
    }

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

    pub fn undoes(mut self, file: &str, keys: &[&str]) -> Self {
        self.undone
            .extend(keys.iter().map(|key| (file.to_owned(), (*key).to_owned())));
        self
    }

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

impl Expected {
    pub fn with_pads(mut self, pads: usize) -> Self {
        self.pads = pads;
        self
    }
}

pub fn expected(when: &[&'static str], file: &str, key: &str, value: &str) -> Expected {
    Expected {
        when: when.to_vec(),
        pads: 0,
        file: file.to_owned(),
        key: key.to_owned(),
        want: Some(vec![value.to_owned()]),
        among: false,
    }
}

pub fn listed(when: &[&'static str], file: &str, key: &str, value: &str) -> Expected {
    Expected {
        among: true,
        ..expected(when, file, key, value)
    }
}

pub fn qt(when: &[&'static str], file: &str, key: &str, value: &str) -> [Expected; 2] {
    [
        expected(when, file, key, value),
        expected(when, file, &format!("{key}\\default"), "false"),
    ]
}

pub fn gone(when: &[&'static str], file: &str, key: &str) -> Expected {
    Expected {
        when: when.to_vec(),
        pads: 0,
        file: file.to_owned(),
        key: key.to_owned(),
        want: None,
        among: false,
    }
}

pub fn dualshock(order: usize) -> ConnectedPad {
    ds4(order)
}

pub fn no_setup(_: &Path) {}

pub fn put(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create a home folder");
    fs::write(path, text).expect("write a home file");
}

pub fn edit(home: &Path, relative: &str, from: &str, to: &str) {
    let text = fs::read_to_string(home.join(relative)).expect("read a home file");
    assert!(text.contains(from), "{relative} lacks {from:?}");
    put(home, relative, &text.replacen(from, to, 1));
}
