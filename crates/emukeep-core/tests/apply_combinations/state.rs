//! What a home holds: its files' bytes, and each file read as keys and values so that two states
//! can be compared key by key. The readers are the test's own, not emukeep's codecs, so a codec
//! that loses something cannot hide it.

mod json;
mod markup;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Every file of a home by its path under it. Equal contents are one allocation (see [`shared`]),
/// so most files are told equal without reading them.
pub type Snapshot = BTreeMap<String, Arc<[u8]>>;

/// A key of a file: the file's path under the home, and the key's path in it.
pub type At = (String, String);

/// Each key of one file with its values, in order. A file that exists has the key `""`.
pub type Keys = BTreeMap<String, Vec<String>>;

/// Each file's keys, shared by every state that holds the same contents.
pub type Doc = BTreeMap<String, Arc<Keys>>;

/// The values `diff` gives each key; `None` for a key that is gone.
pub type Diff = BTreeMap<At, Option<Vec<String>>>;

/// What stands for the home's own path in a file's bytes, so that two homes compare.
const HOME: &str = "$HOME";

/// The key of a file for how its lines end and whether it starts with a byte order mark, which a
/// reader of keys does not see. A file with no line end has none.
pub const ENDS: &str = "line ends";

/// The one allocation for `bytes`: a run reads the same few files many thousands of times.
pub fn shared(bytes: &[u8]) -> Arc<[u8]> {
    static SEEN: LazyLock<Mutex<HashSet<Arc<[u8]>>>> = LazyLock::new(Mutex::default);
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = seen.get(bytes) {
        return Arc::clone(found);
    }
    let found: Arc<[u8]> = Arc::from(bytes);
    seen.insert(Arc::clone(&found));
    found
}

/// `bytes` with each `from` replaced by `to`, when it is text.
fn replaced(bytes: &[u8], from: &str, to: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    text.contains(from)
        .then(|| text.replace(from, to).into_bytes())
}

/// `last` is what the home held when last read, where most files still are.
pub fn snapshot(home: &Path, last: &Snapshot) -> Snapshot {
    let path_of_home = home.to_str().expect("a home with a UTF-8 path");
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
                let name = name.to_string_lossy().into_owned();
                let bytes = replaced(&bytes, path_of_home, HOME).unwrap_or(bytes);
                let bytes = match last.get(&name) {
                    Some(held) if **held == *bytes => Arc::clone(held),
                    _ => shared(&bytes),
                };
                found.insert(name, bytes);
            }
        }
    }
    found
}

/// Makes the files of `home`, which hold `now`, hold `wanted`. A folder left empty goes too, so
/// that an apply finds none of the folders the one before it made.
pub fn restore(home: &Path, now: &Snapshot, wanted: &Snapshot) {
    let path_of_home = home.to_str().expect("a home with a UTF-8 path");
    for name in now.keys().filter(|name| !wanted.contains_key(*name)) {
        let path = home.join(name);
        fs::remove_file(&path).expect("remove a file of the home");
        for folder in path.ancestors().skip(1).take_while(|at| *at != home) {
            // It fails on a folder that still holds something, which stays, as do those above it.
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
    for (name, bytes) in wanted {
        if now.get(name) != Some(bytes) {
            let path = home.join(name);
            fs::create_dir_all(path.parent().expect("a parent")).expect("create a home folder");
            match replaced(bytes, HOME, path_of_home) {
                Some(bytes) => fs::write(path, bytes),
                None => fs::write(path, bytes),
            }
            .expect("restore a home file");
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
    state
        .iter()
        .map(|(name, bytes)| (name.clone(), parsed(name, bytes)))
        .collect()
}

/// The keys of a file called `name` that holds `bytes`, read once for each contents.
fn parsed(name: &str, bytes: &Arc<[u8]>) -> Arc<Keys> {
    type Read = HashMap<(Format, Arc<[u8]>), Arc<Keys>>;
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Mutex::default);
    let format = Format::of(name);
    let key = (format, Arc::clone(bytes));
    let lock = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = lock().get(&key) {
        return Arc::clone(found);
    }
    let mut keys = Keys::from([(String::new(), Vec::new())]);
    for (at, value) in format.keys(bytes) {
        keys.entry(at).or_default().push(value);
    }
    if let Some(ends) = ends(bytes) {
        keys.insert(ENDS.to_owned(), vec![ends]);
    }
    Arc::clone(lock().entry(key).or_insert_with(|| Arc::new(keys)))
}

fn ends(bytes: &[u8]) -> Option<String> {
    let lines = bytes.iter().filter(|byte| **byte == b'\n').count();
    let crlf = bytes.windows(2).filter(|pair| pair == b"\r\n").count();
    let kind = match (lines, crlf) {
        (0, _) => return None,
        (_, 0) => "LF",
        (lines, crlf) if lines == crlf => "CRLF",
        _ => "mixed",
    };
    let mark = bytes.starts_with(b"\xef\xbb\xbf");
    Some(format!("{kind}{}", if mark { " after a mark" } else { "" }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Format {
    Ini,
    Json,
    Xml,
    Yaml,
    Text,
}

impl Format {
    fn of(name: &str) -> Self {
        match name.rsplit('.').next().unwrap_or_default() {
            "ini" | "cfg" | "opt" | "rmp" | "sh" => Self::Ini,
            "json" => Self::Json,
            "xml" => Self::Xml,
            "yml" | "yaml" => Self::Yaml,
            _ => Self::Text,
        }
    }

    fn keys(self, bytes: &[u8]) -> Vec<(String, String)> {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return vec![("bytes".to_owned(), format!("{bytes:?}"))];
        };
        match self {
            Self::Ini => ini(text),
            Self::Json => json::keys(text),
            Self::Xml => markup::xml(text),
            Self::Yaml => markup::yaml(text),
            Self::Text => vec![("text".to_owned(), text.to_owned())],
        }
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

/// The values of the key `at` in `doc`.
pub fn value<'a>(doc: &'a Doc, at: &At) -> Option<&'a Vec<String>> {
    doc.get(&at.0)?.get(&at.1)
}

/// What changed from `before` to `after`.
pub fn diff(before: &Doc, after: &Doc) -> Diff {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let mut found = Diff::new();
    for name in names {
        let (old, new) = (before.get(name), after.get(name));
        if let (Some(old), Some(new)) = (old, new)
            && Arc::ptr_eq(old, new)
        {
            continue;
        }
        for key in old.into_iter().chain(new).flat_map(|keys| keys.keys()) {
            let value = new.and_then(|keys| keys.get(key));
            if old.and_then(|keys| keys.get(key)) != value {
                found.insert((name.clone(), key.clone()), value.cloned());
            }
        }
    }
    found
}
