//! What a home holds: its files' bytes, and each file read as keys and values so that two states
//! can be compared key by key. The readers are the test's own, not emukeep's codecs, so a codec
//! that loses something cannot hide it.

mod json;
mod markup;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Every file of a home by its path under it.
pub type Snapshot = BTreeMap<String, Vec<u8>>;

/// A key of a file: the file's path under the home, and the key's path in it.
pub type At = (String, String);

/// Each key with its values, in order. A file that exists has the key `""`.
pub type Doc = BTreeMap<At, Vec<String>>;

/// The values `diff` gives each key; `None` for a key that is gone.
pub type Diff = BTreeMap<At, Option<Vec<String>>>;

/// What stands for the home's own path in a file's bytes, so that two homes compare.
const HOME: &[u8] = b"$HOME";

/// `bytes` with each `from` replaced by `to`.
fn replaced(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut found = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at..].starts_with(from) {
            found.extend_from_slice(to);
            at += from.len();
        } else {
            found.push(bytes[at]);
            at += 1;
        }
    }
    found
}

pub fn snapshot(home: &Path) -> Snapshot {
    let mut found = Snapshot::new();
    let mut folders = vec![home.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("read a home folder") {
            let path = entry.expect("read a home entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(home).expect("under the home");
                let bytes = fs::read(&path).expect("read a home file");
                let bytes = replaced(&bytes, home.as_os_str().as_encoded_bytes(), HOME);
                found.insert(name.to_string_lossy().into_owned(), bytes);
            }
        }
    }
    found
}

/// Makes the files of `home`, which hold `now`, hold `wanted`.
pub fn restore(home: &Path, now: &Snapshot, wanted: &Snapshot) {
    for name in now.keys().filter(|name| !wanted.contains_key(*name)) {
        fs::remove_file(home.join(name)).expect("remove a file of the home");
    }
    for (name, bytes) in wanted {
        if now.get(name) != Some(bytes) {
            let path = home.join(name);
            fs::create_dir_all(path.parent().expect("a parent")).expect("create a home folder");
            let bytes = replaced(bytes, HOME, home.as_os_str().as_encoded_bytes());
            fs::write(path, bytes).expect("restore a home file");
        }
    }
}

/// The names of the files that differ between two states.
pub fn differing(before: &Snapshot, after: &Snapshot) -> BTreeSet<String> {
    before
        .keys()
        .chain(after.keys())
        .filter(|name| before.get(*name) != after.get(*name))
        .cloned()
        .collect()
}

pub fn read(state: &Snapshot) -> Doc {
    read_those(state, |_| true)
}

/// The keys of the files of `state` that `wanted` takes.
pub fn read_those(state: &Snapshot, wanted: impl Fn(&str) -> bool) -> Doc {
    let mut doc = Doc::new();
    for (name, bytes) in state.iter().filter(|(name, _)| wanted(name)) {
        doc.insert((name.clone(), String::new()), Vec::new());
        for (key, value) in keys(name, bytes) {
            doc.entry((name.clone(), key)).or_default().push(value);
        }
    }
    doc
}

fn keys(name: &str, bytes: &[u8]) -> Vec<(String, String)> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return vec![("bytes".to_owned(), format!("{bytes:?}"))];
    };
    let extension = name.rsplit('.').next().unwrap_or_default();
    match extension {
        "ini" | "cfg" | "opt" | "rmp" | "sh" => ini(text),
        "json" => json::keys(text),
        "xml" => markup::xml(text),
        "yml" | "yaml" => markup::yaml(text),
        _ => vec![("text".to_owned(), text.to_owned())],
    }
}

/// `section/key` for each `key = value` line; any other line that is not blank is kept under
/// `section/#`, so that a lost comment shows.
fn ini(text: &str) -> Vec<(String, String)> {
    let mut section = String::new();
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
            found.push((format!("{section}/"), "[]".to_owned()));
        } else if let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with('#')) {
            found.push((format!("{section}/{}", key.trim()), value.trim().to_owned()));
        } else if !line.is_empty() {
            found.push((format!("{section}/#"), line.to_owned()));
        }
    }
    found
}

/// What changed from `before` to `after`.
pub fn diff(before: &Doc, after: &Doc) -> Diff {
    before
        .keys()
        .chain(after.keys())
        .filter(|at| before.get(*at) != after.get(*at))
        .map(|at| (at.clone(), after.get(at).cloned()))
        .collect()
}

pub fn overlay(doc: &mut Doc, diff: &Diff) {
    for (at, values) in diff {
        match values {
            Some(values) => doc.insert(at.clone(), values.clone()),
            None => doc.remove(at),
        };
    }
}
