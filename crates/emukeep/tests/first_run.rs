//! First runs through the binary on a temp home: the real runner and launcher, a fake `gamescope`
//! on the fixture `PATH` and fake emulator scripts. Nothing real is started.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Skips gamescope's own options and runs what follows `--`, on no display.
const GAMESCOPE: &str = "#!/bin/sh\n\
    if [ \"$1\" = --help ]; then echo '--backend headless'; exit 0; fi\n\
    while [ \"$1\" != -- ]; do shift; done\n\
    shift\n\
    exec \"$@\"\n";

/// A build that writes its own config, as a real one does on a first run, and records how it was
/// started.
const WRITES: &str = "printf '%s|%s|%s|%s' \"$HOME\" \"${WAYLAND_DISPLAY-unset}\" \"$QT_QPA_PLATFORM\" \"${XDG_CONFIG_HOME-unset}\" > \"$HOME/started\"\n\
    printf '[Own]\\nown = 1\\n' > \"$HOME/.config/demo/a.ini\"\n";

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

fn script(home: &Path, relative: &str, body: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    emukeep_testkit::write_executable(&path, body);
}

/// A process name no other home has: the process list is the machine's.
fn process_name(home: &Path, tag: &str) -> String {
    let name = home.file_name().expect("a name").to_string_lossy();
    let tail: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("{tag}{tail}").chars().take(15).collect()
}

fn target(home: &Path, name: &str, file: &str, first_run: &str) {
    write(
        home,
        &format!(".config/emukeep/emulators/{name}.toml"),
        &format!(
            "{first_run}\
             [paths]\n\"{file}\" = {{ path = \"~/.config/{name}/{file}\", format = \"ini\" }}\n\
             [process]\nname = \"{}\"\n\
             [\"{file}\".Video]\nScale = 200\n",
            process_name(home, name)
        ),
    );
}

/// A home with a `demo` generic target that was never run, whose build is `body`, and a `z` one
/// with a config, applied after it.
fn home(body: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    script(home.path(), "bin/gamescope", GAMESCOPE);
    script(home.path(), "bin/demo", &format!("#!/bin/sh\n{body}"));
    target(
        home.path(),
        "demo",
        "a.ini",
        "first_run = { command = [\"~/bin/demo\"] }\nstart = [\"~/bin/game\"]\n",
    );
    target(home.path(), "zed", "z.ini", "");
    write(home.path(), ".config/zed/z.ini", "[Video]\nScale = 100\n");
    home
}

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_emukeep"));
    command
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("bin"))
        .env("WAYLAND_DISPLAY", "wayland-test")
        .env("FLATPAK_SYSTEM_DIR", home.join("no-flatpak"))
        .env("EMUKEEP_SYSFS", home.join("sys"))
        .env("EMUKEEP_DEV_INPUT", home.join("dev-input"));
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home, args).output().expect("run emukeep")
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn read(home: &Path, relative: &str) -> String {
    fs::read_to_string(home.join(relative)).unwrap_or_default()
}

#[test]
fn a_target_never_run_is_started_on_the_real_home_off_the_desktop_then_written() {
    let home = home(WRITES);

    let output = run(home.path(), &["apply"]);

    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let config = read(home.path(), ".config/demo/a.ini");
    assert!(
        config.contains("own = 1") && config.contains("Scale = 200"),
        "{config}"
    );
    assert_eq!(
        read(home.path(), "started"),
        format!("{}|emukeep-no-wayland|xcb|unset", home.path().display())
    );
    assert!(
        said(&output).contains("started it once"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_dry_run_starts_nothing() {
    let home = home(WRITES);

    let output = run(home.path(), &["apply", "--dry-run"]);

    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(
        said(&output).contains("would start it once"),
        "{}",
        said(&output)
    );
    assert!(!home.path().join("started").exists());
    assert!(!home.path().join(".config/demo").exists());
}

#[test]
fn a_build_that_ends_without_writing_is_refused_and_the_others_are_applied() {
    let home = home("exit 0\n");

    let output = run(home.path(), &["apply"]);

    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let said = said(&output);
    assert!(said.contains("before its config was written"), "{said}");
    assert!(said.contains("start it once"), "{said}");
    assert!(!home.path().join(".config/demo").exists());
    assert!(read(home.path(), ".config/zed/z.ini").contains("200"));
}

#[test]
fn without_gamescope_only_that_target_is_refused_and_nothing_is_started() {
    let home = home(WRITES);
    script(
        home.path(),
        "bin/gamescope",
        "#!/bin/sh\necho no such backend\n",
    );

    let output = run(home.path(), &["apply"]);

    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(said(&output).contains("headless"), "{}", said(&output));
    assert!(!home.path().join("started").exists());
    assert!(read(home.path(), ".config/zed/z.ini").contains("200"));
}

#[test]
fn ctrl_c_or_sigterm_during_a_first_run_kills_the_build_and_removes_what_it_made() {
    for signal in ["-INT", "-TERM"] {
        let home = home(
            "printf half > \"$HOME/.config/demo/a.ini.part\"\n\
             printf '%s' \"$$\" > \"$HOME/pid\"\n\
             exec /bin/sleep 40\n",
        );
        let child = command(home.path(), &["apply"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run emukeep");
        let began = Instant::now();
        while read(home.path(), "pid").is_empty() {
            assert!(began.elapsed() < Duration::from_secs(20), "never started");
            std::thread::sleep(Duration::from_millis(20));
        }
        let build = read(home.path(), "pid");

        let sent = Command::new("/bin/kill")
            .args([signal, &child.id().to_string()])
            .status()
            .expect("kill");
        assert!(sent.success());
        let output = child.wait_with_output().expect("emukeep ends");

        let said = said(&output);
        assert_eq!(output.status.code(), Some(1), "{signal}: {said}");
        assert!(said.contains("interrupted"), "{said}");
        assert!(!home.path().join(".config/demo/a.ini").exists());
        assert!(
            read(home.path(), ".config/zed/z.ini").contains("100"),
            "nothing more is applied: {said}"
        );
        assert!(
            !Path::new("/proc").join(&build).exists(),
            "the build is still there"
        );
        assert!(
            !home
                .path()
                .join(".local/state/emukeep/first-run-failed")
                .exists(),
            "a stop is not a failure"
        );
    }
}

#[test]
fn the_first_game_of_a_never_run_install_already_has_the_intents_settings() {
    let home = home(WRITES);
    script(
        home.path(),
        "bin/game",
        "#!/bin/sh\n/bin/cat \"$HOME/.config/demo/a.ini\" > \"$HOME/at-start\"\n",
    );

    let output = run(home.path(), &["launch", "demo"]);

    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(read(home.path(), "at-start").contains("Scale = 200"));
}

#[test]
fn a_failed_first_run_is_logged_and_the_game_still_starts() {
    let home = home("exit 0\n");
    script(
        home.path(),
        "bin/game",
        "#!/bin/sh\nprintf ran > \"$HOME/at-start\"\n",
    );

    let output = run(home.path(), &["launch", "demo"]);

    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(read(home.path(), "at-start"), "ran");
    let log = read(home.path(), ".local/state/emukeep/launch.log");
    assert!(log.contains("start it once"), "{log}");
}

#[test]
fn launch_does_not_repeat_a_failed_first_run_until_apply_has_made_it() {
    let home = home("printf x >> \"$HOME/starts\"\nexit 0\n");
    script(home.path(), "bin/game", "#!/bin/sh\nexit 0\n");
    let starts = || read(home.path(), "starts").len();
    let launch = || {
        let output = run(home.path(), &["launch", "demo"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    };

    launch();
    launch();
    assert_eq!(starts(), 1, "the second launch starts the game at once");
    let log = read(home.path(), ".local/state/emukeep/launch.log");
    assert!(log.contains("launch does not try again"), "{log}");
    assert!(log.contains("emukeep apply demo"), "{log}");

    run(home.path(), &["apply"]);
    assert_eq!(starts(), 2, "apply tries again");

    script(home.path(), "bin/demo", &format!("#!/bin/sh\n{WRITES}"));
    let output = run(home.path(), &["apply"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));

    // The failure is forgotten: a config removed later gets a first run at launch again.
    fs::remove_dir_all(home.path().join(".config/demo")).expect("remove the config");
    launch();
    assert!(read(home.path(), ".config/demo/a.ini").contains("Scale = 200"));
}

#[test]
fn a_config_the_user_made_since_forgets_the_failed_first_run() {
    let home = home("exit 0\n");
    script(home.path(), "bin/game", "#!/bin/sh\nexit 0\n");
    run(home.path(), &["launch", "demo"]);
    let record = home
        .path()
        .join(".local/state/emukeep/first-run-failed/demo");
    assert!(record.exists());

    write(home.path(), ".config/demo/a.ini", "[Video]\nScale = 100\n");
    run(home.path(), &["launch", "demo"]);

    assert!(!record.exists());
}

#[test]
fn a_missing_gamescope_is_not_remembered_as_a_failed_first_run() {
    let home = home(WRITES);
    script(home.path(), "bin/game", "#!/bin/sh\nexit 0\n");
    script(home.path(), "bin/gamescope", "#!/bin/sh\necho none\n");
    run(home.path(), &["launch", "demo"]);

    script(home.path(), "bin/gamescope", GAMESCOPE);
    run(home.path(), &["launch", "demo"]);

    assert!(read(home.path(), ".config/demo/a.ini").contains("Scale = 200"));
}
