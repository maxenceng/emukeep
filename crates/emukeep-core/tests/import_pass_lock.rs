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

    assert!(
        Lock::try_acquire(&path).expect("no error").is_some(),
        "released when dropped"
    );
}

#[test]
fn a_lock_held_by_another_process_is_refused_and_released_when_that_process_ends() {
    let state = tempfile::tempdir().expect("state");
    let path = state.path().join("import.lock");
    fs::write(&path, "").expect("the lock file");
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
