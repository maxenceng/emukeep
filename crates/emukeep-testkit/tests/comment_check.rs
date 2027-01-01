use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

const COMMENT: &str = concat!("/", "/ why\nfn a() {}\n");

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-no-comments.sh")
}

fn repository(files: &[(&str, &str)]) -> TempDir {
    let root = tempfile::tempdir().expect("a temp dir");
    for (path, contents) in files {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(path, contents).expect("write a file");
    }
    git(root.path(), &["init", "-q"]);
    git(root.path(), &["add", "-A"]);
    root
}

fn outside_the_callers_repository(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(variable);
    }
    command
}

fn git(root: &Path, arguments: &[&str]) {
    let output = outside_the_callers_repository("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .output()
        .expect("run git");
    assert!(output.status.success(), "{output:?}");
}

fn check(root: &Path) -> Output {
    outside_the_callers_repository(script())
        .arg(root)
        .output()
        .expect("run the check")
}

fn assert_fails_saying(output: &Output, expected: &str) {
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains(expected), "no `{expected}` in: {said}");
}

#[test]
fn files_without_a_comment_pass() {
    let root = repository(&[
        ("crates/a/src/lib.rs", "fn a() {}\n"),
        ("Makefile", "test: ## Run every test\n\tcargo test\n"),
    ]);

    let output = check(root.path());

    assert!(output.status.success(), "{output:?}");
}

#[test]
fn a_comment_fails_with_its_file_and_line() {
    for (path, contents) in [
        ("crates/a/src/b.rs", COMMENT),
        ("crates/a/src/b.rs", concat!("/", "// why\nfn a() {}\n")),
        ("Cargo.toml", "# why\n[workspace]\n"),
        ("scripts/run.sh", "# why\necho\n"),
    ] {
        let root = repository(&[("crates/a/src/lib.rs", "fn a() {}\n"), (path, contents)]);

        assert_fails_saying(&check(root.path()), &format!("{path}:1: comment"));
    }
}

#[test]
fn a_comment_in_a_file_not_added_to_git_yet_fails() {
    let root = repository(&[("crates/a/src/lib.rs", "fn a() {}\n")]);
    fs::write(root.path().join("crates/a/src/new.rs"), COMMENT).expect("write a file");

    assert_fails_saying(&check(root.path()), "crates/a/src/new.rs:1: comment");
}

#[test]
fn only_the_fixtures_of_a_crates_tests_may_hold_comments() {
    let source = ("crates/a/src/lib.rs", "fn a() {}\n");
    let fixture = repository(&[source, ("crates/a/tests/fixtures/home/a.yml", "# why\n")]);
    let elsewhere = repository(&[source, ("crates/a/src/fixtures/a.yml", "# why\n")]);

    assert!(check(fixture.path()).status.success());
    assert_fails_saying(&check(elsewhere.path()), "a.yml:1: comment");
}

#[test]
fn a_check_that_finds_no_file_to_read_fails() {
    let empty = repository(&[]);
    let only_fixtures = repository(&[("crates/a/tests/fixtures/a.rs", "fn a() {}\n")]);
    let no_repository = tempfile::tempdir().expect("a temp dir");

    for root in [&empty, &only_fixtures, &no_repository] {
        assert_fails_saying(&check(root.path()), "nothing to check");
    }
}

#[test]
fn a_file_that_cannot_be_read_fails() {
    let root = repository(&[("crates/a/src/lib.rs", "fn a() {}\n")]);
    fs::write(root.path().join("crates/a/src/b.rs"), b"\xff").expect("write a file");

    assert_fails_saying(&check(root.path()), "b.rs: cannot be read");
}

#[test]
fn a_file_named_like_an_option_does_not_hide_a_comment() {
    let root = repository(&[("-h", "text\n"), ("src/b.rs", COMMENT)]);
    fs::write(root.path().join("+listed-first"), "text\n").expect("write a file");

    assert_fails_saying(&check(root.path()), "src/b.rs:1: comment");
}

#[test]
fn a_file_list_git_did_not_finish_fails() {
    let root = repository(&[("src/a.rs", "fn a() {}\n")]);
    let tools = tempfile::tempdir().expect("a temp dir");
    emukeep_testkit::write_executable(
        &tools.path().join("git"),
        "#!/bin/sh\nprintf 'src/a.rs\\0'\nexit 128\n",
    );
    let path = std::env::var_os("PATH").expect("a PATH");
    let folders = std::iter::once(tools.path().to_owned()).chain(std::env::split_paths(&path));

    let output = outside_the_callers_repository(script())
        .arg(root.path())
        .env("PATH", std::env::join_paths(folders).expect("a PATH"))
        .output()
        .expect("run the check");

    assert_fails_saying(&output, "git could not list the files");
}

#[test]
fn a_machine_without_python3_fails() {
    let root = repository(&[("crates/a/src/lib.rs", "fn a() {}\n")]);
    let tools = tempfile::tempdir().expect("a temp dir");
    for tool in ["bash", "dirname", "git"] {
        let found = std::env::split_paths(&std::env::var_os("PATH").expect("a PATH"))
            .map(|folder| folder.join(tool))
            .find(|path| path.is_file())
            .expect("the tool is installed");
        symlink(found, tools.path().join(tool)).expect("link a tool");
    }

    let output = outside_the_callers_repository(script())
        .arg(root.path())
        .env("PATH", tools.path())
        .output()
        .expect("run the check");

    assert_fails_saying(&output, "python3 is not installed");
}
