//! The freedesktop Trash, written by emukeep itself: a file on the home trash's filesystem goes
//! there, one on another mount goes to that mount's `.Trash-<uid>`, and one that neither can take
//! stays where it is. Two filesystems are faked by a function that says which device a path is on.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use emukeep_core::import::trash::Trash;

const UID: u32 = 1000;
/// 2026-12-24T10:00:00 UTC.
const DELETED: u64 = 1_798_106_400;

struct Rig {
    root: tempfile::TempDir,
}

impl Rig {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("root");
        fs::create_dir_all(root.path().join("home/Downloads/switch")).expect("home");
        fs::create_dir_all(root.path().join("mnt/disk/Downloads/switch")).expect("mount");
        Self { root }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.path().join(relative)
    }

    fn file(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.path(relative);
        fs::write(&path, text).expect("fixture file");
        path
    }

    fn trash(&self) -> PathBuf {
        self.path("home/.local/share/Trash")
    }

    /// Everything under `mnt/disk` is on the second device, the rest on the first.
    fn trashing(&self, path: &Path) -> Result<PathBuf, String> {
        let mount = fs::canonicalize(self.path("mnt/disk")).expect("mount point");
        let device = |path: &Path| Some(if path.starts_with(&mount) { 2 } else { 1 });
        Trash::at(&self.trash(), UID, &device, &|| {
            SystemTime::UNIX_EPOCH + Duration::from_secs(DELETED)
        })
        .trash(path)
    }
}

fn names(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(folder)
        .expect("list")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_file_on_the_homes_filesystem_goes_to_the_home_trash_with_its_trashinfo() {
    let rig = Rig::new();
    let file = rig.file("home/Downloads/switch/Game [0100].nsp", "bytes");

    let kept = rig.trashing(&file).expect("trashed");

    assert!(!file.exists(), "moved, not copied");
    assert_eq!(kept, rig.trash().join("files/Game [0100].nsp"));
    assert_eq!(fs::read_to_string(&kept).expect("kept"), "bytes");
    let info =
        fs::read_to_string(rig.trash().join("info/Game [0100].nsp.trashinfo")).expect("info");
    let home = fs::canonicalize(rig.path("home")).expect("home");
    assert_eq!(
        info,
        format!(
            "[Trash Info]\nPath={}/Downloads/switch/Game%20%5B0100%5D.nsp\nDeletionDate=2026-12-24T10:00:00\n",
            home.display()
        )
    );
}

#[test]
fn a_name_that_is_taken_gets_a_number_and_its_own_trashinfo() {
    let rig = Rig::new();
    let first = rig.file("home/Downloads/switch/a.nsp", "one");
    let kept_first = rig.trashing(&first).expect("first");
    let second = rig.file("home/Downloads/switch/a.nsp", "two");
    let third = rig.file("home/Downloads/switch/b.nsp", "x");
    fs::rename(&third, rig.path("home/Downloads/a.nsp")).expect("a third of that name");

    let kept_second = rig.trashing(&second).expect("second");
    let kept_third = rig
        .trashing(&rig.path("home/Downloads/a.nsp"))
        .expect("third");

    assert_eq!(kept_first.file_name().expect("name"), "a.nsp");
    assert_eq!(kept_second.file_name().expect("name"), "a (2).nsp");
    assert_eq!(kept_third.file_name().expect("name"), "a (3).nsp");
    assert_eq!(fs::read_to_string(&kept_first).expect("kept"), "one");
    assert_eq!(fs::read_to_string(&kept_second).expect("kept"), "two");
    assert_eq!(
        names(&rig.trash().join("info")),
        [
            "a (2).nsp.trashinfo",
            "a (3).nsp.trashinfo",
            "a.nsp.trashinfo"
        ]
    );
}

#[test]
fn a_folder_goes_whole_and_a_link_goes_as_a_link() {
    let rig = Rig::new();
    let folder = rig.path("home/Downloads/switch/Game");
    fs::create_dir_all(folder.join("data")).expect("folder");
    fs::write(folder.join("data/pack.bin"), "x").expect("file");
    let target = rig.file("home/Downloads/real.nsp", "real");
    let link = rig.path("home/Downloads/switch/link.nsp");
    symlink(&target, &link).expect("link");

    let kept_folder = rig.trashing(&folder).expect("folder");
    let kept_link = rig.trashing(&link).expect("link");

    assert_eq!(
        fs::read_to_string(kept_folder.join("data/pack.bin")).expect("kept"),
        "x"
    );
    assert!(fs::symlink_metadata(&kept_link).expect("kept").is_symlink());
    assert_eq!(
        fs::read_to_string(&target).expect("the target is untouched"),
        "real"
    );
}

#[test]
fn a_file_on_another_mount_goes_to_that_mounts_own_trash_with_a_path_relative_to_it() {
    let rig = Rig::new();
    let file = rig.file("mnt/disk/Downloads/switch/a.nsp", "bytes");

    let kept = rig.trashing(&file).expect("trashed");

    let topdir = fs::canonicalize(rig.path("mnt/disk")).expect("topdir");
    assert_eq!(kept, topdir.join(".Trash-1000/files/a.nsp"));
    assert!(
        !rig.trash().join("files/a.nsp").exists(),
        "not in the home trash"
    );
    let info = fs::read_to_string(topdir.join(".Trash-1000/info/a.nsp.trashinfo")).expect("info");
    assert!(info.contains("\nPath=Downloads/switch/a.nsp\n"), "{info}");
}

#[test]
fn when_no_trash_can_be_written_the_file_stays_and_the_reason_is_given() {
    let rig = Rig::new();
    let other = rig.file("mnt/disk/Downloads/switch/a.nsp", "bytes");
    emukeep_testkit::close_folder(&rig.path("mnt/disk"));
    let why = rig.trashing(&other).expect_err("no trash to write");
    emukeep_testkit::reopen_folder(&rig.path("mnt/disk"));

    assert!(why.contains(".Trash-1000"), "{why}");
    assert!(other.exists(), "left where it was");

    let home_file = rig.file("home/Downloads/switch/b.nsp", "bytes");
    fs::create_dir_all(rig.path("home/.local/share")).expect("share");
    emukeep_testkit::close_folder(&rig.path("home/.local/share"));
    let why = rig.trashing(&home_file).expect_err("no trash to write");
    emukeep_testkit::reopen_folder(&rig.path("home/.local/share"));

    assert!(why.contains("Trash"), "{why}");
    assert!(home_file.exists(), "left where it was");
}
