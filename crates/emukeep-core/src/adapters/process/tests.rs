use super::*;

fn process(root: &Path, pid: &str, comm: &str, cmdline: &[u8]) {
    let dir = root.join(pid);
    fs::create_dir_all(&dir).expect("create a process dir");
    fs::write(dir.join("comm"), format!("{comm}\n")).expect("write comm");
    fs::write(dir.join("cmdline"), cmdline).expect("write cmdline");
}

#[test]
fn a_process_goes_by_its_command_name_and_the_name_of_its_first_argument() {
    let root = tempfile::tempdir().expect("temp dir");
    process(
        root.path(),
        "101",
        "rpcs3",
        b"/opt/rpcs3/rpcs3\0--no-gui\0game.iso\0",
    );
    process(root.path(), "202", "AppRun", b"/tmp/.mount_x/AppRun\0");
    fs::create_dir(root.path().join("self")).expect("a non-process entry");
    fs::write(root.path().join("uptime"), "1 2\n").expect("a non-process file");

    let mut names = SystemProcesses::at(root.path())
        .process_names()
        .expect("listed");
    names.sort();
    assert_eq!(names, ["AppRun", "AppRun", "rpcs3", "rpcs3"]);
}

#[test]
fn a_process_that_vanished_half_way_is_not_an_error() {
    let root = tempfile::tempdir().expect("temp dir");
    fs::create_dir(root.path().join("303")).expect("an empty process dir");
    assert_eq!(
        SystemProcesses::at(root.path())
            .process_names()
            .expect("listed"),
        Vec::<String>::new()
    );
}

#[test]
fn an_unreadable_proc_is_an_error_not_an_empty_list() {
    let root = tempfile::tempdir().expect("temp dir");
    let missing = root.path().join("nope");
    assert!(SystemProcesses::at(missing).process_names().is_err());
}

#[test]
fn flatpak_ps_output_is_one_app_id_per_line() {
    assert_eq!(
        parse_flatpak_ps("net.rpcs3.RPCS3\n\n org.ppsspp.PPSSPP \n"),
        ["net.rpcs3.RPCS3", "org.ppsspp.PPSSPP"]
    );
    assert!(parse_flatpak_ps("").is_empty());
}

#[test]
fn a_process_also_has_the_executable_it_runs_whatever_it_is_called() {
    let root = tempfile::tempdir().expect("temp dir");
    // An AppImage's command name is `AppRun` and its first argument is the AppImage, renamed
    // however the user likes; what it runs is the binary inside.
    process(root.path(), "101", "AppRun", b"/apps/renamed.AppImage\0");
    std::os::unix::fs::symlink(
        "/tmp/.mount_renamed/usr/bin/pcsx2-qt",
        root.path().join("101/exe"),
    )
    .expect("link exe");
    // No exe link: another user's process, or one that exited.
    process(root.path(), "202", "bash", b"bash\0");
    fs::create_dir(root.path().join("self")).expect("a non-process entry");

    let executables = SystemProcesses::at(root.path())
        .executables()
        .expect("listed");

    assert_eq!(
        executables,
        [PathBuf::from("/tmp/.mount_renamed/usr/bin/pcsx2-qt")]
    );
}

#[test]
fn an_unreadable_proc_has_no_list_of_executables_either() {
    let root = tempfile::tempdir().expect("temp dir");
    let missing = root.path().join("nope");
    assert!(SystemProcesses::at(missing).executables().is_err());
}

struct Runs(Vec<PathBuf>);

impl ProcessList for Runs {
    fn process_names(&self) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn flatpak_apps(&self) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn executables(&self) -> io::Result<Vec<PathBuf>> {
        Ok(self.0.clone())
    }
}

#[test]
fn an_executable_is_matched_by_its_file_name() {
    let runs = Runs(vec![PathBuf::from("/tmp/.mount_x/usr/bin/pcsx2-qt")]);
    assert_eq!(runs_executable(&runs, "pcsx2-qt"), RunState::Running);
    assert_eq!(runs_executable(&runs, "pcsx2"), RunState::NotRunning);
    assert_eq!(
        runs_executable(&Runs(vec![]), "pcsx2-qt"),
        RunState::NotRunning
    );
}

#[test]
fn a_process_list_that_does_not_list_executables_leaves_it_not_known() {
    struct Names;
    impl ProcessList for Names {
        fn process_names(&self) -> io::Result<Vec<String>> {
            Ok(Vec::new())
        }
        fn flatpak_apps(&self) -> io::Result<Vec<String>> {
            Ok(Vec::new())
        }
    }
    // Claiming none run would be a guess: a list that cannot say leaves it not known.
    assert_eq!(runs_executable(&Names, "pcsx2-qt"), RunState::CannotList);
}
