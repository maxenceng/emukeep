use std::os::unix::fs::PermissionsExt;

use super::*;

/// A runtime that unpacks a table of members, where the real one would unpack the AppImage's own.
#[derive(Debug)]
struct Members(Vec<(&'static str, &'static str)>);

impl AppImageRuntime for Members {
    fn extract(&self, _image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        for (path, text) in self.0.iter().filter(|(path, _)| matches(pattern, path)) {
            let file = into.join(EXTRACTED).join(path);
            fs::create_dir_all(file.parent().expect("a parent"))?;
            fs::write(file, text)?;
        }
        Ok(())
    }
}

/// The patterns these tests use: a path, or a path whose last part is `*.xml`.
fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        Some((head, tail)) => path.starts_with(head) && path.ends_with(tail),
        None => pattern == path,
    }
}

#[test]
fn what_matches_is_extracted_under_a_folder_that_goes_away_with_it() {
    let runtime = Members(vec![
        ("usr/share/metainfo/app.xml", "<releases/>"),
        ("usr/bin/app", "binary"),
    ]);

    let extracted = extract(
        &runtime,
        Path::new("/apps/a.AppImage"),
        "usr/share/metainfo/*.xml",
    )
    .expect("extracted");

    let root = extracted.root().to_owned();
    assert_eq!(
        fs::read_to_string(root.join("usr/share/metainfo/app.xml")).expect("read"),
        "<releases/>"
    );
    assert!(!root.join("usr/bin/app").exists(), "only the pattern");
    let scratch = root.parent().expect("the scratch folder").to_owned();
    drop(extracted);
    assert!(!scratch.exists(), "the scratch folder is removed");
}

#[test]
fn nothing_matching_is_an_empty_extraction_not_an_error() {
    let extracted =
        extract(&Members(vec![]), Path::new("/apps/a.AppImage"), "usr/x").expect("extracted");
    assert!(!extracted.root().join("usr/x").exists());
}

#[test]
fn a_failing_runtime_leaves_no_scratch_folder_behind() {
    #[derive(Debug)]
    struct Fails(std::sync::Mutex<Option<PathBuf>>);
    impl AppImageRuntime for Fails {
        fn extract(&self, _: &Path, _: &str, into: &Path) -> io::Result<()> {
            *self.0.lock().expect("lock") = Some(into.to_owned());
            Err(io::Error::other("no"))
        }
    }
    let runtime = Fails(std::sync::Mutex::new(None));

    assert!(extract(&runtime, Path::new("/apps/a.AppImage"), "*").is_err());

    let scratch = runtime.0.lock().expect("lock").clone().expect("it ran");
    assert!(!scratch.exists());
}

/// A shell script standing for an AppImage: its runtime answers `--appimage-extract`.
fn script(dir: &Path, body: &str, mode: u32) -> PathBuf {
    let path = dir.join("stand-in.AppImage");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write the script");
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("chmod");
    path
}

/// Runs `attempt` again while the script is "text file busy": another test's `fork` may hold the
/// script's write handle for a moment, though it was closed here before the run.
fn retry_while_busy<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..50 {
        match attempt() {
            Err(err) if err.kind() == io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result,
        }
    }
    attempt()
}

#[test]
fn the_images_own_runtime_is_asked_to_extract_the_pattern_into_the_scratch_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    // Extracts into the current folder, as the AppImage runtime does, and records what it was asked.
    let image = script(
        dir.path(),
        r#"[ "$1" = "--appimage-extract" ] || exit 2
mkdir -p squashfs-root/usr/share/metainfo
printf '%s' "$2" > squashfs-root/usr/share/metainfo/asked"#,
        0o755,
    );

    let extracted = retry_while_busy(|| extract(&RunsImage, &image, "usr/share/metainfo/*.xml"))
        .expect("extracted");

    assert_eq!(
        fs::read_to_string(extracted.root().join("usr/share/metainfo/asked")).expect("read"),
        "usr/share/metainfo/*.xml"
    );
}

#[test]
fn an_image_that_is_not_executable_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = script(dir.path(), "exit 0", 0o644);
    assert!(extract(&RunsImage, &image, "*").is_err());
}

#[test]
fn an_image_whose_runtime_fails_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = script(dir.path(), "exit 3", 0o755);
    let err = extract(&RunsImage, &image, "*").expect_err("refused");
    assert!(err.to_string().contains("exited"), "{err}");
}

#[test]
fn an_app_is_told_by_its_name_in_any_case_and_listed_in_name_order() {
    let dir = tempfile::tempdir().expect("temp dir");
    for name in ["Eden-b.AppImage", "eden.appimage", "EDEN-a.APPIMAGE"] {
        fs::write(dir.path().join(name), "").expect("write an image");
    }
    for name in ["eden.AppImage.zsync", "not-eden.AppImage", "eden-notes.txt"] {
        fs::write(dir.path().join(name), "").expect("write another file");
    }
    fs::create_dir(dir.path().join("eden-dir.AppImage")).expect("a folder");

    let found: Vec<String> = named(dir.path(), "eden")
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();

    assert_eq!(
        found,
        ["EDEN-a.APPIMAGE", "Eden-b.AppImage", "eden.appimage"]
    );
    assert!(named(&dir.path().join("missing"), "eden").is_empty());
}

/// Counts how often the image is really asked to unpack, over a table of members.
#[derive(Debug)]
struct Counting {
    members: Members,
    asked: std::sync::atomic::AtomicUsize,
}

impl AppImageRuntime for Counting {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        self.asked
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.members.extract(image, pattern, into)
    }
}

#[test]
fn an_image_asked_for_the_same_files_twice_is_unpacked_once() {
    let counting = std::sync::Arc::new(Counting {
        members: Members(vec![("usr/bin/app", "binary")]),
        asked: std::sync::atomic::AtomicUsize::new(0),
    });
    let remembering = RemembersImages::over(counting.clone());

    let first = extract(&remembering, Path::new("/apps/a.AppImage"), "usr/bin/app").expect("first");
    let second =
        extract(&remembering, Path::new("/apps/a.AppImage"), "usr/bin/app").expect("second");
    let other =
        extract(&remembering, Path::new("/apps/b.AppImage"), "usr/bin/app").expect("other image");
    let pattern =
        extract(&remembering, Path::new("/apps/a.AppImage"), "usr/bin/*").expect("other files");

    for extracted in [&first, &second, &other, &pattern] {
        assert_eq!(
            fs::read_to_string(extracted.root().join("usr/bin/app")).expect("read"),
            "binary"
        );
    }
    assert_eq!(counting.asked.load(std::sync::atomic::Ordering::Relaxed), 3);
}

#[test]
fn an_image_that_cannot_be_unpacked_is_asked_again_and_not_remembered_as_failed() {
    #[derive(Debug)]
    struct Fails(std::sync::atomic::AtomicUsize);
    impl AppImageRuntime for Fails {
        fn extract(&self, _: &Path, _: &str, _: &Path) -> io::Result<()> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Err(io::Error::other("not an image"))
        }
    }
    let fails = std::sync::Arc::new(Fails(std::sync::atomic::AtomicUsize::new(0)));
    let remembering = RemembersImages::over(fails.clone());

    assert!(extract(&remembering, Path::new("/apps/a.AppImage"), "x").is_err());
    assert!(extract(&remembering, Path::new("/apps/a.AppImage"), "x").is_err());

    assert_eq!(fails.0.load(std::sync::atomic::Ordering::Relaxed), 2);
}
