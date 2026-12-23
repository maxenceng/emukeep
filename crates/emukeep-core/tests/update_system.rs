//! The probe's real ports, on real processes and a real inotify: a started build is closed by
//! SIGTERM, a build that ignores it is killed, a write in a watched folder is seen, and the
//! engine's cap ends a build that never writes.

use std::fs;
use std::time::{Duration, Instant};

use emukeep_core::adapters::{CloseMethod, ProbeRecipe, StartMode, WriteMoment};
use emukeep_core::update::{
    self, Display, Launch, Launcher as _, SystemClock, SystemLauncher, SystemWatcher, Watcher as _,
};

fn launch(dir: &std::path::Path, program: &str, args: &[&str]) -> Launch {
    Launch {
        program: program.into(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        env: Vec::new(),
        unset: Vec::new(),
        dir: dir.to_owned(),
        display: Display::None,
        flatpak_app: None,
    }
}

fn wait_for_exit(build: &mut dyn update::Running) -> Option<update::Exit> {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(10) {
        if let Some(exit) = build.exit() {
            return Some(exit);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn a_started_build_runs_until_it_is_terminated() {
    let dir = tempfile::tempdir().expect("dir");
    let mut build = SystemLauncher::new()
        .launch(&launch(dir.path(), "/bin/sleep", &["30"]))
        .expect("started");

    assert_eq!(build.exit(), None);
    build.terminate();

    assert!(wait_for_exit(build.as_mut()).is_some(), "SIGTERM ended it");
}

#[test]
fn a_build_that_ignores_sigterm_is_killed() {
    let dir = tempfile::tempdir().expect("dir");
    let mut build = SystemLauncher::new()
        .launch(&launch(
            dir.path(),
            "/bin/sh",
            &["-c", "trap '' TERM; while :; do /bin/sleep 1; done"],
        ))
        .expect("started");

    build.terminate();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(build.exit(), None, "it ignored the signal");
    build.kill();

    assert!(build.exit().is_some());
}

#[test]
fn a_write_in_a_watched_folder_is_seen_and_a_quiet_folder_is_not() {
    let dir = tempfile::tempdir().expect("dir");
    let mut watch = SystemWatcher
        .watch(&[dir.path().join("config.ini")])
        .expect("watching");

    assert!(!watch.written(Duration::from_millis(50)), "nothing written");
    fs::write(dir.path().join("config.ini"), "x").expect("write");

    assert!(watch.written(Duration::from_secs(2)));
}

#[test]
fn a_config_opened_but_not_yet_closed_is_not_written() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().expect("dir");
    let config = dir.path().join("config.ini");
    let mut watch = SystemWatcher
        .watch(std::slice::from_ref(&config))
        .expect("watching");

    let mut file = fs::File::create(&config).expect("create");
    file.write_all(b"half").expect("write");
    assert!(
        !watch.written(Duration::from_millis(200)),
        "a file being written is not saved yet"
    );
    drop(file);

    assert!(watch.written(Duration::from_secs(2)));
}

#[test]
fn a_log_written_first_does_not_end_the_wait_for_the_config() {
    let dir = tempfile::tempdir().expect("dir");
    let config = dir.path().join("config.ini");
    let mut watch = SystemWatcher
        .watch(std::slice::from_ref(&config))
        .expect("watching");

    fs::write(dir.path().join("emulator.log"), "starting").expect("write");
    assert!(
        !watch.written(Duration::from_millis(200)),
        "a log is not the config"
    );
    fs::write(&config, "x").expect("write");

    assert!(watch.written(Duration::from_secs(2)));
}

#[test]
fn a_build_that_never_writes_is_killed_at_the_cap_and_the_probe_says_so() {
    let dir = tempfile::tempdir().expect("dir");
    let recipe = ProbeRecipe::new(StartMode::NoDisplay, CloseMethod::Sigterm, Vec::new())
        .writing(WriteMoment::AtStart);
    let began = Instant::now();

    let result = update::execute(
        &launch(dir.path(), "/bin/sleep", &["60"]),
        &recipe,
        &[dir.path().join("config.ini")],
        &update::Ports {
            launcher: &SystemLauncher::new(),
            watcher: &SystemWatcher,
            clock: &SystemClock::new(),
            interrupted: &|| false,
        },
        Duration::from_secs(1),
    );

    let reason = result.expect_err("a probe that timed out");
    assert!(
        reason.contains("timed out") && reason.contains("killed"),
        "{reason}"
    );
    assert!(began.elapsed() < Duration::from_secs(10), "the cap held");
}

#[test]
fn a_sandbox_is_asked_through_the_same_env_the_build_runs_behind() {
    // A `flatpak` that runs what follows the app id, as `--command=env` does in the sandbox, with
    // nothing of the caller's environment.
    let dir = tempfile::tempdir().expect("temp dir");
    let flatpak = dir.path().join("flatpak");
    fs::write(
        &flatpak,
        "#!/bin/sh\nwhile [ \"$1\" != the.App ]; do shift; done\nshift\nexec /usr/bin/env -i \"$@\"\n",
    )
    .expect("write");
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&flatpak, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let mut asked = launch(
        dir.path(),
        flatpak.to_str().expect("utf-8"),
        &[
            "run",
            "--command=env",
            "the.App",
            "XDG_CONFIG_HOME=/scratch/config",
            "QT_QPA_PLATFORM=xcb",
            "the-app-wrapper",
            "--fullscreen",
        ],
    );
    asked.flatpak_app = Some("the.App".to_owned());

    let seen = SystemLauncher::new()
        .sandbox_env(&asked, &["XDG_CONFIG_HOME", "XDG_DATA_HOME"])
        .expect("the sandbox answers");

    assert_eq!(seen, [Some("/scratch/config".to_owned()), None]);
}
