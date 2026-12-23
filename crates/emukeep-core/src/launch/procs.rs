//! The processes under the emulator's, read from `/proc`: which host pids its windows' clients
//! may have.
//!
//! Only host pids are kept. A pid inside a Flatpak's sandbox (its own pid namespace, `NSpid`) is
//! 1, 2 or 3 in every sandbox, so it would match another Flatpak app's window as well.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// `root` and every process below it, by the pid the host sees.
pub fn tree_pids(proc_root: &Path, root: u32) -> BTreeSet<u32> {
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let Ok(entries) = fs::read_dir(proc_root) else {
        return BTreeSet::from([root]);
    };
    for entry in entries.filter_map(Result::ok) {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        // A process may exit between listing and reading: it is simply not there.
        if let Some(parent) = parent_of(&entry.path()) {
            children.entry(parent).or_default().push(pid);
        }
    }
    let mut found = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(pid) = pending.pop() {
        if !found.insert(pid) {
            continue;
        }
        pending.extend(children.get(&pid).into_iter().flatten().copied());
    }
    found
}

/// The parent pid in the `stat` file of a process: the field after the command, which is in
/// parentheses and may hold anything, spaces and parentheses too.
fn parent_of(dir: &Path) -> Option<u32> {
    let stat = fs::read_to_string(dir.join("stat")).ok()?;
    let after_comm = &stat[stat.rfind(')')? + 1..];
    after_comm.split_whitespace().nth(1)?.parse().ok()
}
