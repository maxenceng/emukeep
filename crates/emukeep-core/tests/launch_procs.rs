//! The pids a window of the emulator may report: the emulator's process, those below it and the
//! pids they have inside a sandbox's namespace. A fixture laid out like `/proc`.

use std::fs;
use std::path::Path;

use emukeep_core::launch::tree_pids;

fn process(root: &Path, pid: u32, comm: &str, parent: u32, nspid: &[u32]) {
    let dir = root.join(pid.to_string());
    fs::create_dir_all(&dir).expect("create a process dir");
    fs::write(
        dir.join("stat"),
        format!("{pid} ({comm}) S {parent} {pid} 1 0 -1\n"),
    )
    .expect("write stat");
    let ns: Vec<String> = nspid.iter().map(u32::to_string).collect();
    fs::write(
        dir.join("status"),
        format!("Name:\t{comm}\nNSpid:\t{}\n", ns.join("\t")),
    )
    .expect("write status");
}

#[test]
fn the_tree_holds_the_process_its_descendants_and_their_sandbox_pids() {
    let proc = tempfile::tempdir().expect("temp dir");
    process(proc.path(), 100, "bwrap", 1, &[100]);
    process(proc.path(), 101, "bwrap", 100, &[101, 1]);
    process(proc.path(), 102, "cemu", 101, &[102, 2]);
    process(proc.path(), 103, "thread (pool) x", 102, &[103, 3]);
    process(proc.path(), 200, "other", 1, &[200]);

    let pids = tree_pids(proc.path(), 100);

    assert_eq!(
        pids.into_iter().collect::<Vec<_>>(),
        [1, 2, 3, 100, 101, 102, 103]
    );
}

#[test]
fn a_process_with_no_proc_entry_is_still_its_own_tree() {
    let proc = tempfile::tempdir().expect("temp dir");

    assert_eq!(
        tree_pids(proc.path(), 55).into_iter().collect::<Vec<_>>(),
        [55]
    );
    assert_eq!(
        tree_pids(Path::new("/path/to/missing"), 55)
            .into_iter()
            .collect::<Vec<_>>(),
        [55]
    );
}
