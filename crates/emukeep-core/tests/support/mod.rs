#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

pub mod appimage;
pub mod apply;
pub mod azahar;
pub mod contract;
pub mod display;
pub mod doctor;
pub mod duckstation;
pub mod eden;
pub mod edits;
pub mod esde;
pub mod first_run;
pub mod flatpak;
pub mod homes;
pub mod hooks;
pub mod layouts;
pub mod pads;
pub mod pass;
pub mod probe;
pub mod prune;
pub mod ps3;
pub mod ps4;
pub mod retroarch;
pub mod rig;
pub mod ryubing;
pub mod switch;
pub mod wiiu;

use emukeep_core::adapters::codec::Format;

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn two_drives(beside: &Path) -> tempfile::TempDir {
    use std::os::unix::fs::MetadataExt as _;
    let dir = tempfile::tempdir_in("/dev/shm").expect("a folder in /dev/shm");
    let device = |path: &Path| fs::metadata(path).expect("there").dev();
    assert_ne!(
        device(dir.path()),
        device(beside),
        "/dev/shm and the temporary folder must be two drives for a move to be a copy"
    );
    dir
}

pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).expect("read a fixture dir") {
            let path = entry.expect("read a fixture dir entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

pub fn codec_fixtures() -> Vec<(PathBuf, Format)> {
    let root = fixtures().join("codec");
    files_under(&root)
        .into_iter()
        .filter_map(|path| format_of(&path).map(|format| (path, format)))
        .collect()
}

fn format_of(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_str()?;
    if matches!(name, "SOURCE" | "README") {
        return None;
    }
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let qt = name.starts_with("qt-");
    Some(match extension {
        "xml" => Format::Xml,
        "json" => Format::Json,
        "yml" | "yaml" => Format::Yaml,
        "toml" => Format::Toml,
        "sh" => Format::Shell,
        "ini" if qt => Format::QtIni,
        "ini" => Format::Ini,
        "cfg" | "opt" => Format::RetroArchCfg,
        other => panic!(
            "{}: no codec is chosen for `.{other}` files; add it to support::format_of",
            path.display()
        ),
    })
}

pub fn read(path: &Path) -> String {
    String::from_utf8(fs::read(path).expect("read a fixture"))
        .unwrap_or_else(|_| panic!("{} is not UTF-8", path.display()))
}

pub fn label(path: &Path) -> String {
    path.strip_prefix(fixtures().join("codec"))
        .expect("a fixture is under fixtures/codec")
        .display()
        .to_string()
}
