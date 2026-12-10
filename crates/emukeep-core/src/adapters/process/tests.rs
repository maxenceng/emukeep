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
