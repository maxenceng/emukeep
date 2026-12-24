//! Fails when test code sets an executable mode outside the testkit.

use emukeep_testkit::executable_modes;
use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("entry"))
    {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Whether the whole file is test code: under a `tests` dir, or, in `src`, a file or folder whose
/// name starts with `tests` or ends with `_tests` (`tests.rs`, `tests/fix.rs`, `eden_tests.rs`).
fn is_test_file(crate_dir: &Path, path: &Path) -> bool {
    let relative = path.strip_prefix(crate_dir).expect("inside the crate");
    let parts: Vec<_> = relative.iter().map(Path::new).collect();
    parts
        .first()
        .is_some_and(|first| *first == Path::new("tests"))
        || parts.iter().skip(1).any(|part| {
            let stem = part.file_stem().unwrap_or_default().to_string_lossy();
            stem.starts_with("tests") || stem.ends_with("_tests")
        })
}

#[test]
fn whole_file_test_modules_are_told_apart_from_production_files() {
    let crate_dir = Path::new("/c");
    for test in [
        "tests/launch.rs",
        "tests/support/rig.rs",
        "src/adapters/appimage/tests.rs",
        "src/pads/tests/fix.rs",
        "src/adapters/version/shipped/eden_tests.rs",
    ] {
        assert!(is_test_file(crate_dir, &crate_dir.join(test)), "{test}");
    }
    for production in ["src/main.rs", "src/update/promote/run.rs", "src/testing.rs"] {
        assert!(
            !is_test_file(crate_dir, &crate_dir.join(production)),
            "{production}"
        );
    }
}

/// The part of the file that is test code: all of it, or what follows the first `#[cfg(test)]`.
/// Returns the line the text starts on (0-based offset) with it.
fn test_code<'a>(crate_dir: &Path, path: &Path, source: &'a str) -> Option<(usize, &'a str)> {
    if is_test_file(crate_dir, path) {
        return Some((0, source));
    }
    let at = source.find("#[cfg(test)]")?;
    Some((source[..at].matches('\n').count(), &source[at..]))
}

/// The crates of the workspace other than the testkit itself.
fn other_crates(workspace: &Path) -> Vec<PathBuf> {
    fs::read_dir(workspace.join("crates"))
        .expect("crates dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_dir() && !p.ends_with("emukeep-testkit"))
        .collect()
}

#[test]
fn the_testkit_is_only_ever_a_dev_dependency() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for crate_dir in other_crates(&workspace) {
        let manifest = fs::read_to_string(crate_dir.join("Cargo.toml")).expect("manifest");
        let mut table = String::new();
        for line in manifest.lines().map(str::trim) {
            if line.starts_with('[') {
                table = line.to_owned();
            } else if line.starts_with("emukeep-testkit") {
                assert_eq!(
                    table,
                    "[dev-dependencies]",
                    "{} names emukeep-testkit outside [dev-dependencies]",
                    crate_dir.display()
                );
            }
        }
    }
}

#[test]
fn test_code_makes_files_executable_only_through_the_testkit() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut problems = Vec::new();
    for crate_dir in other_crates(&workspace) {
        let mut files = Vec::new();
        for sub in ["src", "tests"] {
            if crate_dir.join(sub).is_dir() {
                rust_files(&crate_dir.join(sub), &mut files);
            }
        }
        for path in files {
            let source = fs::read_to_string(&path).expect("read source");
            let Some((skipped, text)) = test_code(&crate_dir, &path, &source) else {
                continue;
            };
            for (line, call) in executable_modes(text) {
                let shown = path.strip_prefix(&workspace).expect("in workspace");
                problems.push(format!("{}:{}: {call}", shown.display(), line + skipped));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "test code sets a file mode that may be executable; write executables with \
         emukeep_testkit::write_executable and change folders with close_folder / reopen_folder:\n{}",
        problems.join("\n")
    );
}
