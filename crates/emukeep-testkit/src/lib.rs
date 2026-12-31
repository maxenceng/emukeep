//! Test-only helpers shared by the emukeep crates' tests.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a dev dependency only: a panic fails the test that called"
)]

pub mod ps3;
pub mod ps4;
mod scan;
pub mod switch;
pub mod wiiu;

pub use scan::executable_modes;

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `contents` to `path` and makes it executable (0o755), from a child process.
///
/// A file this process writes holds a write handle, and a `fork` made by a test on another thread
/// inherits it until that child execs; an exec of the file in that window fails with "text file
/// busy" (ETXTBSY), inside production code a test cannot retry. The child process holds the handle
/// instead and is gone before this returns, so no handle in this process ever exists.
///
/// # Panics
///
/// When the child cannot be started or does not exit successfully.
pub fn write_executable(path: &Path, contents: impl AsRef<[u8]>) {
    let mut child = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("start /bin/sh to write an executable");
    let mut stdin = child.stdin.take().expect("piped stdin");
    // A writer that cannot create the file exits before reading its input: the broken pipe is
    // then not the failure, its exit status below is.
    if let Err(err) = stdin.write_all(contents.as_ref()) {
        assert_eq!(
            err.kind(),
            std::io::ErrorKind::BrokenPipe,
            "send the file's bytes to the writer of {}: {err}",
            path.display()
        );
    }
    drop(stdin);
    #[expect(
        clippy::disallowed_methods,
        reason = "its input was just closed, so the writer ends"
    )]
    let status = child.wait().expect("wait for the writer");
    assert!(
        status.success(),
        "writing the executable {} failed: {status}",
        path.display()
    );
}

/// Makes the folder unwritable (0o555), so creating or removing an entry in it fails.
///
/// # Panics
///
/// When the folder's permissions cannot be changed.
pub fn close_folder(path: &Path) {
    set_folder_mode(path, 0o555);
}

/// Makes the folder unlistable and unwritable (0o000), so reading or listing it fails too.
///
/// # Panics
///
/// When the folder's permissions cannot be changed.
pub fn lock_folder(path: &Path) {
    set_folder_mode(path, 0o000);
}

/// Makes the folder listable and writable again (0o755), so the temp dir around it can be removed.
///
/// # Panics
///
/// When the folder's permissions cannot be changed.
pub fn reopen_folder(path: &Path) {
    set_folder_mode(path, 0o755);
}

fn set_folder_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .unwrap_or_else(|e| panic!("chmod {mode:o} {}: {e}", path.display()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn an_executable_is_written_whole_and_runs() {
        let dir = std::env::temp_dir().join(format!("testkit-exec-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("hello");
        write_executable(&path, "#!/bin/sh\necho hi\n");
        assert_eq!(
            fs::read_to_string(&path).expect("read"),
            "#!/bin/sh\necho hi\n"
        );
        assert_eq!(
            fs::metadata(&path).expect("meta").permissions().mode() & 0o777,
            0o755
        );
        let out = Command::new(&path).output().expect("run");
        assert_eq!(out.stdout, b"hi\n");
        fs::remove_dir_all(&dir).expect("clean");
    }

    #[test]
    #[should_panic(expected = "failed")]
    fn a_path_that_cannot_be_written_panics() {
        write_executable(Path::new("/nonexistent-dir-for-testkit/x"), "x");
    }

    #[test]
    #[should_panic(expected = "failed")]
    fn a_large_body_for_a_path_that_cannot_be_written_panics_on_the_exit_status() {
        // Larger than a pipe's buffer, so the writer's early exit breaks the pipe mid-write.
        write_executable(
            Path::new("/nonexistent-dir-for-testkit/x"),
            vec![b'x'; 1 << 20],
        );
    }
}
