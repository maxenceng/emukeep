//! The lock that keeps two import runs from working on one watch folder at once: one `flock` on a
//! file under the state folder, held while a run lasts and gone with the process that held it.

use std::fs;
use std::process::{Command, Stdio};

use emukeep_core::import::pass::Lock;

#[test]
fn a_second_attempt_fails_while_the_first_is_held_and_succeeds_once_it_is_dropped() {
    let state = tempfile::tempdir().expect("state");
    let path = state.path().join("emukeep/import.lock");

    let first = Lock::try_acquire(&path)
        .expect("no error")
        .expect("the first is held");
    let second = Lock::try_acquire(&path).expect("no error");
    assert!(
        second.is_none(),
        "the lock is held: a second attempt does not get it"
    );
    drop(first);

    // A test on another thread may have forked while this lock was held, and that child keeps its
    // copy of the descriptor until it execs: the lock is free once the last copy is closed.
    let began = std::time::Instant::now();
    while Lock::try_acquire(&path).expect("no error").is_none() {
        assert!(began.elapsed().as_secs() < 5, "released when dropped");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The lock is the kernel's, so a run that dies without cleaning up does not leave it held.
#[test]
fn a_lock_held_by_another_process_is_refused_and_released_when_that_process_ends() {
    let state = tempfile::tempdir().expect("state");
    let path = state.path().join("import.lock");
    fs::write(&path, "").expect("the lock file");
    // One shell takes the lock on fd 9 with util-linux's flock(1) and then becomes `sleep`, so the
    // process that dies is the one that holds the lock.
    let mut holder = Command::new("/bin/sh")
        .args([
            "-c",
            "exec 9>>\"$1\" && flock --exclusive 9 && exec /bin/sleep 30",
            "sh",
        ])
        .arg(&path)
        .stdin(Stdio::null())
        .spawn()
        .expect("start the holder");
    // Wait until the holder has the lock.
    let began = std::time::Instant::now();
    while Lock::try_acquire(&path).expect("no error").is_some() {
        assert!(
            began.elapsed().as_secs() < 5,
            "the holder never took the lock"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert!(Lock::try_acquire(&path).expect("no error").is_none());
    holder.kill().expect("stop the holder");
    holder.wait().expect("reap it");

    assert!(Lock::try_acquire(&path).expect("no error").is_some());
}
