//! Rules on the source files of a Cargo workspace whose crates are under `crates/`: no file is too
//! long, every file is compiled, and no crate depends on `mockall`. It reads the files and
//! `Cargo.lock` only, so it can be copied into another project as it is (dev-dependency: tempfile).
//!
//! Each check takes the workspace root and returns what is wrong; one that finds nothing to read,
//! or cannot read a file, is itself wrong.
//!
//! It follows `mod` lines from the crate roots Cargo finds by itself. A project that builds a file
//! another way (`include!`, a `path` in its `Cargo.toml`) has to teach [`is_crate_root`] about it.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use tempfile::TempDir;

const MAX_LINES: usize = 1000;
const BANNED_CRATE: &str = "mockall";

/// The `.rs` files of one crate, `target` left out.
struct Sources {
    crate_dir: PathBuf,
    files: Vec<PathBuf>,
}

/// Every crate under `crates/` and its sources; the problem, when there is nothing to check.
fn sources(root: &Path) -> Result<Vec<Sources>, String> {
    // With no `..` left in it, a file is spelled the same whether listed or named by a `#[path]`.
    let root = fs::canonicalize(root)
        .map_err(|err| format!("{} cannot be read: {err}", root.display()))?;
    let crates_dir = root.join("crates");
    let mut found = Vec::new();
    for crate_dir in entries(&crates_dir)? {
        if !crate_dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        for path in entries(&crate_dir)? {
            if path.file_name().is_some_and(|name| name != "target") {
                collect(&path, &mut files)?;
            }
        }
        if files.is_empty() {
            return Err(format!(
                "no .rs file in {}: remove the folder, or point this check at the sources",
                crate_dir.display()
            ));
        }
        found.push(Sources { crate_dir, files });
    }
    if found.is_empty() {
        return Err(format!(
            "no crate in {}: point this check at the workspace root",
            crates_dir.display()
        ));
    }
    Ok(found)
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let cannot = |err: std::io::Error| format!("{} cannot be read: {err}", dir.display());
    let mut paths = fs::read_dir(dir)
        .map_err(cannot)?
        .map(|entry| entry.map(|entry| entry.path()).map_err(cannot))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    Ok(paths)
}

/// Adds `path`, or the `.rs` files under it, to `files`.
fn collect(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_dir() {
        for entry in entries(path)? {
            collect(&entry, files)?;
        }
    } else if path.extension().is_some_and(|extension| extension == "rs") {
        files.push(path.to_owned());
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|err| format!("{} cannot be read: {err}", path.display()))
}

/// The files of more than [`MAX_LINES`] lines.
fn long_files(root: &Path) -> Vec<String> {
    let crates = match sources(root) {
        Ok(crates) => crates,
        Err(problem) => return vec![problem],
    };
    crates
        .iter()
        .flat_map(|sources| &sources.files)
        .filter_map(|path| match read(path) {
            Err(problem) => Some(problem),
            Ok(text) => {
                let lines = text.lines().count();
                (lines > MAX_LINES).then(|| {
                    format!(
                        "{} has {lines} lines, over {MAX_LINES}: split it by concern into modules",
                        path.display()
                    )
                })
            }
        })
        .collect()
}

/// The files that no `mod` line reaches from a crate root, which the compiler drops without a
/// word, their tests included.
fn unbuilt_files(root: &Path) -> Vec<String> {
    let crates = match sources(root) {
        Ok(crates) => crates,
        Err(problem) => return vec![problem],
    };
    let mut problems = Vec::new();
    for Sources { crate_dir, files } in &crates {
        let mut reached = BTreeSet::new();
        // Each with whether its child modules are looked for beside it, as for `mod.rs`.
        let mut queue: Vec<(PathBuf, bool)> = files
            .iter()
            .filter(|path| is_crate_root(crate_dir, path))
            .map(|path| (path.clone(), true))
            .collect();
        while let Some((file, is_mod_rs)) = queue.pop() {
            if !reached.insert(file.clone()) {
                continue;
            }
            match read(&file) {
                Ok(text) => queue.extend(modules(&file, is_mod_rs, &text)),
                Err(problem) => problems.push(problem),
            }
        }
        problems.extend(files.iter().filter(|file| !reached.contains(*file)).map(|file| {
            format!(
                "{} is not part of the build: no `mod` line leads to it. Add the line to its parent module, or delete the file",
                file.display()
            )
        }));
    }
    problems
}

/// Whether Cargo builds `path` as a crate of its own, without being told to in the manifest.
fn is_crate_root(crate_dir: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(crate_dir) else {
        return false;
    };
    let parts: Vec<&str> = relative.iter().filter_map(|part| part.to_str()).collect();
    matches!(
        parts.as_slice(),
        ["build.rs"]
            | ["src", "lib.rs" | "main.rs"]
            | ["src", "bin", _]
            | ["src", "bin", _, "main.rs"]
            | ["tests" | "examples" | "benches", _]
            | ["tests" | "examples" | "benches", _, "main.rs"]
    )
}

/// The files the `mod x;` lines of `file` load, each with whether it is read as a `mod.rs`.
fn modules(file: &Path, is_mod_rs: bool, text: &str) -> Vec<(PathBuf, bool)> {
    let beside = file.parent().unwrap_or(Path::new(""));
    let own = match file.file_stem() {
        Some(stem) if !is_mod_rs => beside.join(stem),
        _ => beside.to_owned(),
    };
    let tokens = tokens(text);
    let mut found = Vec::new();
    // One entry for each open brace: the folder of the inline module it opens, if it opens one.
    let mut braces: Vec<Option<PathBuf>> = Vec::new();
    // The `path` attributes ahead of the next module, each with whether it always holds: one in a
    // `cfg_attr` may not, so the usual places count beside it.
    let mut path_attributes: Vec<(&str, bool)> = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        match &tokens[at..] {
            [Token::Word(path), Token::Punct('='), Token::Text(value), ..] if path == "path" => {
                let before = &tokens[..at];
                let always = matches!(before, [.., Token::Punct('#'), Token::Punct('[')]);
                path_attributes.push((value, always));
                at += 3;
                continue;
            }
            [
                Token::Word(keyword),
                Token::Word(name),
                Token::Punct(end @ (';' | '{')),
                ..,
            ] if keyword == "mod" => {
                let inline = braces.iter().rev().flatten().next();
                let folder = inline.unwrap_or(&own);
                // A `#[path]` outside every inline module starts from the file's own folder.
                let start = inline.map_or(beside, PathBuf::as_path);
                let mut always = None;
                for (path, holds) in path_attributes.drain(..) {
                    let path = normal(&start.join(path));
                    if holds {
                        always = Some(path);
                    } else if *end == ';' && path.symlink_metadata().is_ok() {
                        // Another platform's file may be absent here.
                        found.push((path, true));
                    }
                }
                if *end == '{' {
                    braces.push(Some(always.unwrap_or_else(|| folder.join(name))));
                } else if let Some(path) = always {
                    found.push((path, true));
                } else {
                    let plain = folder.join(format!("{name}.rs"));
                    let nested = folder.join(name).join("mod.rs");
                    // Neither is there when the crate does not compile, or a `cfg_attr` names the file.
                    if plain.symlink_metadata().is_ok() {
                        found.push((plain, false));
                    } else if nested.symlink_metadata().is_ok() {
                        found.push((nested, true));
                    }
                }
                at += 3;
                continue;
            }
            [Token::Punct('{'), ..] => {
                braces.push(None);
                path_attributes.clear();
            }
            [Token::Punct('}'), ..] => {
                braces.pop();
                path_attributes.clear();
            }
            [Token::Punct(';'), ..] => path_attributes.clear(),
            _ => {}
        }
        at += 1;
    }
    found
}

/// `path` with its `.` and `..` resolved by name.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

enum Token {
    Word(String),
    /// What a string literal holds, escapes as written.
    Text(String),
    Punct(char),
}

/// The tokens of Rust source, as far as finding modules needs: comments are gone, and nothing
/// inside a literal is taken for code.
fn tokens(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let next_is = |at: usize, wanted: char| chars.get(at) == Some(&wanted);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        at += 1;
        if c == '/' && next_is(at, '/') {
            while chars.get(at).is_some_and(|&c| c != '\n') {
                at += 1;
            }
        } else if c == '/' && next_is(at, '*') {
            let mut depth = 1;
            at += 1;
            while depth > 0 && at < chars.len() {
                if chars[at] == '*' && next_is(at + 1, '/') {
                    depth -= 1;
                    at += 2;
                } else if chars[at] == '/' && next_is(at + 1, '*') {
                    depth += 1;
                    at += 2;
                } else {
                    at += 1;
                }
            }
        } else if c == '"' {
            let start = at;
            while chars.get(at).is_some_and(|&c| c != '"') {
                at += if chars[at] == '\\' { 2 } else { 1 };
            }
            let end = at.min(chars.len());
            tokens.push(Token::Text(chars[start..end].iter().collect()));
            at += 1;
        } else if c == '\'' {
            // A character literal is skipped whole; a lifetime is only its quote.
            if next_is(at, '\\') {
                at += 2;
                while chars.get(at).is_some_and(|&c| c != '\'') {
                    at += 1;
                }
                at += 1;
            } else if next_is(at + 1, '\'') {
                at += 2;
            }
        } else if is_word(c) {
            let start = at - 1;
            while chars.get(at).is_some_and(|&c| is_word(c)) {
                at += 1;
            }
            let word: String = chars[start..at].iter().collect();
            let hashes = chars[at..].iter().take_while(|&&c| c == '#').count();
            if matches!(word.as_str(), "r" | "br" | "cr") && next_is(at + hashes, '"') {
                // A raw string ends at a quote followed by as many hashes as it began with.
                let start = at + hashes + 1;
                let closes = |end: usize| {
                    chars[end] == '"' && (1..=hashes).all(|hash| next_is(end + hash, '#'))
                };
                let end = (start..chars.len()).find(|&end| closes(end));
                let end = end.unwrap_or(chars.len());
                tokens.push(Token::Text(chars[start..end].iter().collect()));
                at = end + 1 + hashes;
            } else if word == "r" && hashes == 1 {
                // A raw identifier: the name follows the `r#`.
                at += 1;
            } else {
                tokens.push(Token::Word(word));
            }
        } else if !c.is_whitespace() {
            tokens.push(Token::Punct(c));
        }
    }
    tokens
}

/// The workspace members that depend on [`BANNED_CRATE`] themselves, read from `Cargo.lock`: a
/// package with no `source` is a member (or a local path dependency), and its `dependencies` hold
/// its renamed, dev, build and target-specific ones too. `--locked` builds keep the file current.
fn mockall_users(root: &Path) -> Vec<String> {
    let lock = match read(&root.join("Cargo.lock")) {
        Ok(lock) => lock,
        Err(problem) => return vec![problem],
    };
    let mut members = 0;
    let mut problems = Vec::new();
    for package in lock.split("[[package]]").skip(1) {
        // The last one is followed by other tables, such as `[[patch.unused]]`.
        let package = package.split("\n[").next().unwrap_or(package);
        let lines: Vec<&str> = package.lines().map(str::trim).collect();
        if lines.iter().any(|line| line.starts_with("source = ")) {
            continue;
        }
        members += 1;
        let name = lines
            .iter()
            .find_map(|line| line.strip_prefix("name = "))
            .map_or("?", |name| name.trim_matches('"'));
        let depends = lines
            .iter()
            .skip_while(|&&line| line != "dependencies = [")
            .skip(1)
            .take_while(|&&line| line != "]")
            .any(|line| line.trim_matches(['"', ',']).split(' ').next() == Some(BANNED_CRATE));
        if depends {
            problems.push(format!(
                "`{name}` depends on {BANNED_CRATE}: remove it, and fake the port by hand, in memory"
            ));
        }
    }
    if members == 0 {
        problems.push(
            "Cargo.lock names no workspace member: run a build, or point this check at the root"
                .to_owned(),
        );
    }
    problems
}

/// A throwaway workspace holding these `(path, contents)` files.
fn tree(files: &[(&str, &str)]) -> TempDir {
    let root = tempfile::tempdir().expect("a temp dir");
    for (path, contents) in files {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(path, contents).expect("write a file");
    }
    root
}

fn real_workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn assert_no_problem(problems: &[String]) {
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

fn assert_problem(problems: &[String], containing: &str) {
    assert!(
        problems.iter().any(|problem| problem.contains(containing)),
        "no problem says `{containing}`: {problems:#?}"
    );
}

#[test]
fn a_file_of_the_limit_passes_and_one_line_more_fails() {
    let at_limit = "//\n".repeat(MAX_LINES);
    let over = "//\n".repeat(MAX_LINES + 1);
    let unterminated = format!("{at_limit}//");
    let root = tree(&[("crates/a/src/lib.rs", &at_limit)]);
    assert_no_problem(&long_files(root.path()));

    for text in [over, unterminated] {
        let root = tree(&[
            ("crates/a/src/lib.rs", "//\n"),
            ("crates/a/tests/t.rs", &text),
        ]);

        assert_problem(&long_files(root.path()), "t.rs has 1001 lines");
    }
}

#[test]
fn the_build_output_is_not_read() {
    let long = "//\n".repeat(MAX_LINES + 1);
    let root = tree(&[
        ("crates/a/src/lib.rs", "//\n"),
        ("crates/a/target/debug/generated.rs", &long),
    ]);

    assert_no_problem(&long_files(root.path()));
    assert_no_problem(&unbuilt_files(root.path()));
}

#[test]
fn a_file_no_mod_line_reaches_is_not_part_of_the_build() {
    let root = tree(&[
        ("crates/a/src/lib.rs", "mod used;\n"),
        ("crates/a/src/used.rs", ""),
        ("crates/a/src/lost.rs", ""),
        ("crates/a/scripts/gen.rs", ""),
    ]);

    let problems = unbuilt_files(root.path());

    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert_problem(&problems, "lost.rs is not part of the build");
    assert_problem(&problems, "gen.rs is not part of the build");
}

#[test]
fn every_crate_root_cargo_finds_starts_the_walk() {
    let root = tree(&[
        ("crates/a/build.rs", ""),
        ("crates/a/src/lib.rs", ""),
        ("crates/a/src/main.rs", ""),
        ("crates/a/src/bin/one.rs", ""),
        ("crates/a/src/bin/two/main.rs", "mod part;"),
        ("crates/a/src/bin/two/part.rs", ""),
        ("crates/a/tests/t.rs", "mod support;"),
        ("crates/a/tests/support/mod.rs", "mod rig;"),
        ("crates/a/tests/support/rig.rs", ""),
        ("crates/a/tests/u/main.rs", ""),
        ("crates/a/examples/e.rs", ""),
        ("crates/a/benches/b.rs", ""),
    ]);

    assert_no_problem(&unbuilt_files(root.path()));
}

#[test]
fn modules_are_found_where_rustc_looks_for_them() {
    let root = tree(&[
        (
            "crates/a/src/lib.rs",
            "pub(crate) mod plain;\n\
             #[cfg(test)] pub mod folder;\n\
             #[path = \"elsewhere/renamed.rs\"]\n\
             #[cfg(unix)]\n\
             mod moved;\n\
             mod r#type;\n\
             mod inline {\n    mod nested;\n    #[path = \"other.rs\"]\n    mod second;\n}\n",
        ),
        (
            "crates/a/src/plain.rs",
            "mod child;\n#[path = \"beside.rs\"]\nmod beside;\nmod block { mod deep; }",
        ),
        ("crates/a/src/plain/child.rs", ""),
        ("crates/a/src/beside.rs", "mod after_path;"),
        ("crates/a/src/after_path.rs", ""),
        ("crates/a/src/plain/block/deep.rs", ""),
        ("crates/a/src/folder/mod.rs", "mod inner;"),
        ("crates/a/src/folder/inner/mod.rs", ""),
        ("crates/a/src/elsewhere/renamed.rs", ""),
        ("crates/a/src/type.rs", ""),
        ("crates/a/src/inline/nested.rs", ""),
        ("crates/a/src/inline/other.rs", ""),
    ]);

    assert_no_problem(&unbuilt_files(root.path()));
}

#[test]
fn a_path_attribute_is_followed_when_the_root_is_spelled_with_dots() {
    let root = tree(&[
        ("crates/a/src/lib.rs", "#[path = \"b.rs\"]\nmod a;"),
        ("crates/a/src/b.rs", ""),
    ]);

    assert_no_problem(&unbuilt_files(&root.path().join("crates/a/../..")));
}

#[test]
fn every_file_a_cfg_attr_may_choose_is_part_of_the_build() {
    let root = tree(&[
        (
            "crates/a/src/lib.rs",
            "#[cfg_attr(unix, path = \"unix.rs\")]\n#[cfg_attr(windows, path = \"windows.rs\")]\nmod imp;\n\
             #[cfg_attr(windows, path = \"absent.rs\")]\nmod other;\n",
        ),
        ("crates/a/src/unix.rs", ""),
        ("crates/a/src/windows.rs", ""),
        ("crates/a/src/other.rs", "mod child;"),
        ("crates/a/src/other/child.rs", ""),
    ]);

    assert_no_problem(&unbuilt_files(root.path()));
}

#[test]
fn a_mod_line_in_a_comment_or_a_string_does_not_count() {
    let root = tree(&[
        (
            "crates/a/src/lib.rs",
            "// mod lost;\n/* outer /* inner */ mod lost; */\n\
             const A: &str = \"\\\" mod lost;\";\nconst B: &str = r#\"\" mod lost;\"#;\n\
             const C: char = '\"'; fn f<'a>(_: &'a str) {}\n",
        ),
        ("crates/a/src/lost.rs", ""),
    ]);

    assert_problem(
        &unbuilt_files(root.path()),
        "lost.rs is not part of the build",
    );
}

#[test]
fn a_member_that_depends_on_mockall_is_a_problem() {
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.1.0\"\n\
                dependencies = [\n \"mockall 0.13.0\",\n]\n\n\
                [[package]]\nname = \"mockall\"\nversion = \"0.13.0\"\nsource = \"registry+x\"\n";
    let root = tree(&[("Cargo.lock", lock)]);

    assert_problem(&mockall_users(root.path()), "`a` depends on mockall");
}

#[test]
fn a_table_after_the_last_package_does_not_hide_its_mockall() {
    let lock = "[[package]]\nname = \"a\"\ndependencies = [\n \"mockall\",\n]\n\n\
                [[patch.unused]]\nname = \"b\"\nsource = \"git+x\"\n";
    let root = tree(&[("Cargo.lock", lock)]);

    assert_problem(&mockall_users(root.path()), "`a` depends on mockall");
}

#[test]
fn mockall_behind_a_dependency_is_not_the_workspaces_choice() {
    let lock = "[[package]]\nname = \"a\"\ndependencies = [\n \"mockall_like\",\n \"b\",\n]\n\n\
                [[package]]\nname = \"b\"\nsource = \"registry+x\"\ndependencies = [\n \"mockall\",\n]\n";
    let root = tree(&[("Cargo.lock", lock)]);

    assert_no_problem(&mockall_users(root.path()));
}

#[test]
fn a_check_that_finds_nothing_to_read_fails() {
    let nothing = tree(&[]);
    let no_source = tree(&[("crates/a/Cargo.toml", ""), ("Cargo.lock", "version = 4\n")]);

    for root in [nothing.path(), no_source.path()] {
        assert_ne!(long_files(root), Vec::<String>::new());
        assert_ne!(unbuilt_files(root), Vec::<String>::new());
        assert_ne!(mockall_users(root), Vec::<String>::new());
    }
}

#[test]
fn a_file_that_cannot_be_read_fails() {
    let root = tree(&[("crates/a/src/lib.rs", "mod gone;")]);
    std::os::unix::fs::symlink("nowhere", root.path().join("crates/a/src/gone.rs"))
        .expect("a dangling link");

    assert_problem(&long_files(root.path()), "gone.rs cannot be read");
    assert_problem(&unbuilt_files(root.path()), "gone.rs cannot be read");
}

#[test]
fn no_rust_file_of_this_workspace_is_too_long() {
    assert_no_problem(&long_files(&real_workspace()));
}

#[test]
fn every_rust_file_of_this_workspace_is_part_of_the_build() {
    assert_no_problem(&unbuilt_files(&real_workspace()));
}

#[test]
fn no_crate_of_this_workspace_depends_on_mockall() {
    assert_no_problem(&mockall_users(&real_workspace()));
}
