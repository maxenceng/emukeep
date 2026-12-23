//! The processes under the emulator's, read from `/proc`: which pids a window of it may report.
//!
//! A window's `_NET_WM_PID` is the pid its client sees, which is another one inside a Flatpak's
//! sandbox (its own pid namespace), so the pids of each process in the namespaces it is seen from
//! are all candidates.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// `root` and every process below it, each by the pid the host sees and by the pids of the
/// namespaces it lives in (`NSpid`).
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
        found.extend(namespace_pids(&proc_root.join(pid.to_string())));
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

/// The pids of the process in each pid namespace it is in, the one the host sees first.
fn namespace_pids(dir: &Path) -> Vec<u32> {
    let Ok(status) = fs::read_to_string(dir.join("status")) else {
        return Vec::new();
    };
    status
        .lines()
        .find_map(|line| line.strip_prefix("NSpid:"))
        .map(|pids| {
            pids.split_whitespace()
                .filter_map(|pid| pid.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}
