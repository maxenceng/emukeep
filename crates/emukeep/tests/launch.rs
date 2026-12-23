//! `emukeep launch` run as a binary on a temp home: a clean environment, never the real one.
//! The emulators are shell scripts in the home that record how they were started; nothing here
//! starts a real emulator or touches a real config.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

const SHELL_EMULATOR: &str = "#!/bin/sh\n";

/// Held by a test that starts an emulator a named adapter knows. Whether `cemu` runs is the
/// machine's process list, which every test shares, so two such tests side by side would refuse
/// each other.
static NAMED_EMULATORS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_named_emulator_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    NAMED_EMULATORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A home with a `demo` generic target: a config that holds `Scale: 100`, an entry that sets 200,
/// and `bin/demo`, an emulator that records the arguments it got, the variable `FROM_INTENT` and
/// the config as it read it at its start.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    write(
        home.path(),
        ".config/demo/config.yml",
        "Video:\n  Scale: 100\n",
    );
    emulator(
        home.path(),
        "bin/demo",
        "printf '%s\\n' \"$@\" > \"$HOME/args\"\nprintf %s \"$FROM_INTENT\" > \"$HOME/variable\"\ncat \"$HOME/.config/demo/config.yml\" > \"$HOME/config-at-start\"\nexit 0\n",
    );
    intent(home.path(), "");
    home
}

/// The name of the process this home's target declares: one no other test's home has, since the
/// process list is the machine's and the tests run side by side. Linux cuts a name at 15 bytes.
fn process_name(home: &Path) -> String {
    let name = home
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    let tail: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .rev()
        .take(10)
        .collect();
    format!("ek-{tail}")
}

fn intent(home: &Path, launch: &str) {
    let process = process_name(home);
    write(
        home,
        ".config/emukeep/emulators/demo.toml",
        &format!(
            "start = [\"~/bin/demo\"]\n\
             [paths]\n\"config.yml\" = {{ path = \"~/.config/demo/config.yml\", format = \"yaml\" }}\n\
             [process]\nname = \"{process}\"\n\
             [\"config.yml\".Video]\nScale = 200\n{launch}"
        ),
    );
}

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

/// An executable shell script at `relative`.
fn emulator(home: &Path, relative: &str, body: &str) {
    write(home, relative, &format!("{SHELL_EMULATOR}{body}"));
    let path = home.join(relative);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make it executable");
}

/// `emukeep launch` with a clean environment: the home, and the folders the tests point it at.
fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_emukeep"));
    command
        .env_clear()
        .env("HOME", home)
        // Flatpak's own variable: the machine's system installation is not looked in.
        .env("FLATPAK_SYSTEM_DIR", home.join("no-flatpak"))
        .env("EMUKEEP_SYSFS", home.join("sys"))
        .env("EMUKEEP_DEV_INPUT", home.join("dev-input"));
    command
}

fn launch(home: &Path, args: &[&str]) -> Output {
    command(home)
        .arg("launch")
        .arg("demo")
        .arg("--")
        .args(args)
        .output()
        .expect("run emukeep")
}

fn read(home: &Path, relative: &str) -> String {
    fs::read_to_string(home.join(relative)).unwrap_or_default()
}

fn log(home: &Path) -> String {
    read(home, ".local/state/emukeep/launch.log")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn launch_applies_the_target_then_starts_the_emulator_with_the_arguments_after_the_dashes() {
    let home = home();

    let output = launch(home.path(), &["-f", "-g", "game.iso"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(read(home.path(), "args"), "-f\n-g\ngame.iso\n");
    assert_eq!(
        read(home.path(), "config-at-start"),
        "Video:\n  Scale: 200\n",
        "the config was written before the emulator started"
    );
    let log = log(home.path());
    assert!(log.contains("step     launch demo -f -g game.iso"), "{log}");
    assert!(log.contains("apply: written"), "{log}");
    assert!(log.contains("ready to start after "), "{log}");
}

#[test]
fn only_a_differing_key_is_written_so_a_second_launch_leaves_the_file_alone() {
    let home = home();
    launch(home.path(), &[]);
    let before = fs::metadata(home.path().join(".config/demo/config.yml"))
        .expect("metadata")
        .modified()
        .expect("mtime");
    std::thread::sleep(Duration::from_millis(30));

    launch(home.path(), &[]);

    let after = fs::metadata(home.path().join(".config/demo/config.yml"))
        .expect("metadata")
        .modified()
        .expect("mtime");
    assert_eq!(before, after);
    assert!(
        log(home.path()).contains("apply: unchanged"),
        "{}",
        log(home.path())
    );
}

/// `sleep` under the name as the home's target declares, running: the process the target declares.
fn running(home: &Path) -> std::process::Child {
    let copy = home.join(process_name(home));
    // A link and not a copy: a file just written cannot be run while another test forks.
    let sleep = ["/bin/sleep", "/usr/bin/sleep"]
        .into_iter()
        .find(|path| Path::new(path).exists())
        .expect("a sleep");
    std::os::unix::fs::symlink(sleep, &copy).expect("link sleep");
    Command::new(copy)
        .arg("30")
        .spawn()
        .expect("start the stand-in")
}

#[test]
fn an_emulator_that_runs_is_refused_and_nothing_is_written_run_or_started() {
    let home = home();
    intent(
        home.path(),
        "[launch]\nbefore = [\"/bin/sh\", \"-c\", \"echo ran > $HOME/hook-ran\"]\n",
    );
    let mut stand_in = running(home.path());
    std::thread::sleep(Duration::from_millis(100));

    let output = launch(home.path(), &[]);

    stand_in.kill().expect("stop the stand-in");
    stand_in.wait().expect("reap it");
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stderr(&output).contains("demo runs"), "{}", stderr(&output));
    assert_eq!(
        read(home.path(), ".config/demo/config.yml"),
        "Video:\n  Scale: 100\n"
    );
    assert!(!home.path().join("args").exists(), "nothing started");
    assert!(!home.path().join("hook-ran").exists(), "no hook ran");
    assert!(log(home.path()).contains("refused"), "{}", log(home.path()));
}

#[test]
fn a_generic_target_that_names_no_start_command_is_the_missing_install_refusal() {
    let home = home();
    write(
        home.path(),
        ".config/emukeep/emulators/demo.toml",
        "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n",
    );

    let output = launch(home.path(), &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("start"), "{}", stderr(&output));
    assert!(!home.path().join("args").exists());
}

#[test]
fn a_named_emulator_with_no_install_is_the_missing_install_refusal() {
    let home = home();

    let output = command(home.path())
        .args(["launch", "dolphin", "--", "-e", "game.iso"])
        .output()
        .expect("run emukeep");

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no install of `dolphin`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_apply_that_is_refused_is_logged_and_the_emulator_still_starts_with_what_is_on_disk() {
    let home = home();
    write(home.path(), ".config/demo/config.yml", "Video: [unclosed\n");

    let output = launch(home.path(), &["game.iso"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(read(home.path(), "args"), "game.iso\n", "it started");
    assert_eq!(
        read(home.path(), ".config/demo/config.yml"),
        "Video: [unclosed\n"
    );
    assert!(
        log(home.path()).contains("failure  apply:"),
        "{}",
        log(home.path())
    );
}

#[test]
fn a_failed_check_of_launch_is_logged_apply_refuses_on_its_own_and_the_emulator_still_starts() {
    let home = home();
    fs::remove_file(home.path().join(".config/demo/config.yml")).expect("remove the config");

    let output = launch(home.path(), &["game.iso"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(read(home.path(), "args"), "game.iso\n", "it started");
    let log = log(home.path());
    assert!(log.contains("a check of launch is missing"), "{log}");
    assert!(log.contains("failure  apply: refused"), "{log}");
    assert!(
        !home.path().join(".config/demo/config.yml").exists(),
        "apply wrote nothing"
    );
    assert!(
        log.contains("drift fix: demo"),
        "the drift fix is not apply's: {log}"
    );
}

#[test]
fn an_intent_that_does_not_load_is_logged_and_a_named_emulator_still_starts_without_entries() {
    let _one = one_named_emulator_at_a_time();
    let home = home();
    // Eden's AppImage, a script: it answers the runtime's extraction with an error, so its
    // version is not read, and records how it is started otherwise.
    emulator(
        home.path(),
        "Applications/eden-test.AppImage",
        "case \"$1\" in --appimage-extract*) exit 1;; esac\nprintf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 0\n",
    );
    write(
        home.path(),
        ".config/emukeep/emulators/eden.toml",
        "not [valid\n",
    );

    let output = command(home.path())
        .args(["launch", "eden", "--", "-g", "game.nsp"])
        .output()
        .expect("run emukeep");

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(read(home.path(), "args"), "-g\ngame.nsp\n");
    let log = log(home.path());
    assert!(log.contains("failure  launch entries:"), "{log}");
    assert!(log.contains("a check of launch is missing"), "{log}");
}

#[test]
fn the_launch_table_sets_the_environment_and_the_extra_arguments_before_the_given_ones() {
    let home = home();
    intent(
        home.path(),
        "[launch]\nenv = { FROM_INTENT = \"mangohud\" }\nargs = [\"--extra\"]\n",
    );

    launch(home.path(), &["game.iso"]);

    assert_eq!(read(home.path(), "variable"), "mangohud");
    assert_eq!(read(home.path(), "args"), "--extra\ngame.iso\n");
}

#[test]
fn the_hook_runs_with_the_rom_and_the_emulator_before_the_start_and_a_failing_one_does_not_stop_it()
{
    let home = home();
    let rom = home.path().join("game.iso");
    fs::write(&rom, "disc").expect("write the ROM");
    intent(
        home.path(),
        "[launch]\nbefore = [\"/bin/sh\", \"-c\", \"printf '%s|%s' \\\"$EMUKEEP_ROM\\\" \\\"$EMUKEEP_EMULATOR\\\" > $HOME/hook; exit 3\"]\n",
    );

    let output = launch(home.path(), &[rom.to_str().expect("UTF-8")]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(read(home.path(), "hook"), format!("{}|demo", rom.display()));
    assert!(read(home.path(), "args").contains("game.iso"), "it started");
    assert!(
        log(home.path()).contains("failure  hook /bin/sh exited with code 3"),
        "{}",
        log(home.path())
    );
}

#[test]
fn a_flatpak_is_started_through_flatpak_run_with_the_environment_of_its_game() {
    let _one = one_named_emulator_at_a_time();
    let home = tempfile::tempdir().expect("temp dir");
    let bin = home.path().join("bin");
    // `flatpak ps` lists nothing running; anything else is how the install is started.
    emulator(
        home.path(),
        "bin/flatpak",
        "[ \"$1\" = ps ] && exit 0\nprintf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 0\n",
    );
    fs::create_dir_all(
        home.path()
            .join(".local/share/flatpak/app/dev.eden_emu.eden/current/active/files"),
    )
    .expect("create a deployment");
    write(
        home.path(),
        ".config/emukeep/emulators/eden.toml",
        "[launch]\nflatpak_env = { MANGOHUD = \"1\" }\n\
         [game.01007300020FA000.launch]\nrom = \"/roms/switch/*.nsp\"\nflatpak_env = { MANGOHUD_CONFIG = \"fps_limit=48\" }\nargs = [\"-f\"]\n",
    );

    let output = command(home.path())
        .env("PATH", &bin)
        .args([
            "launch",
            "eden",
            "--",
            "-g",
            "/roms/switch/Astral Chain [01007300020FA000].nsp",
        ])
        .output()
        .expect("run emukeep");

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        read(home.path(), "args"),
        "run\n--env=MANGOHUD=1\n--env=MANGOHUD_CONFIG=fps_limit=48\ndev.eden_emu.eden\n-f\n-g\n/roms/switch/Astral Chain [01007300020FA000].nsp\n"
    );
}

#[test]
fn cemu_stays_the_parent_and_the_launch_exits_with_its_code() {
    let _one = one_named_emulator_at_a_time();
    let home = tempfile::tempdir().expect("temp dir");
    emulator(
        home.path(),
        "Applications/cemu-test.AppImage",
        "case \"$1\" in --appimage-extract*) exit 1;; esac\nprintf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 4\n",
    );
    fs::create_dir_all(home.path().join("dev-input")).expect("an empty dev/input");

    let output = command(home.path())
        .args(["launch", "cemu", "--", "-f", "-g", "game.wua"])
        .output()
        .expect("run emukeep");

    assert_eq!(output.status.code(), Some(4), "{}", stderr(&output));
    assert_eq!(read(home.path(), "args"), "-f\n-g\ngame.wua\n");
    assert!(
        log(home.path()).contains("the emulator exited with code 4"),
        "{}",
        log(home.path())
    );
}

#[test]
fn automap_on_for_the_target_gets_no_drift_fix_and_the_log_says_how_to_let_emukeep_keep_them() {
    let _one = one_named_emulator_at_a_time();
    let home = tempfile::tempdir().expect("temp dir");
    emulator(
        home.path(),
        "Applications/cemu-test.AppImage",
        "case \"$1\" in --appimage-extract*) exit 1;; esac\nexit 0\n",
    );
    fs::create_dir_all(home.path().join("dev-input")).expect("an empty dev/input");
    write(
        home.path(),
        ".config/EmuDeck/settings.json",
        "{\n  \"automap\": {\n    \"dolphin\": false,\n    \"yuzu\": false,\n    \"cemu\": true\n  }\n}\n",
    );
    write(
        home.path(),
        ".config/EmuDeck/settings.sh",
        "autoMapDolphin=false\nautoMapCemu=true\nautoMapSwitch=false\n",
    );

    let output = command(home.path())
        .args(["launch", "cemu", "--", "-g", "game.wua"])
        .output()
        .expect("run emukeep");

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let log = log(home.path());
    assert!(log.contains("warning  no drift fix:"), "{log}");
    assert!(
        log.contains("not under emukeep launch: turn it off in EmuDeck"),
        "{log}"
    );
    assert!(!log.contains("drift fix: cemu"), "{log}");
}

/// A home with Eden as a Flatpak whose own libSDL3 is only loaded inside its sandbox, and a fake
/// `flatpak` that lists no pads there after `delay` seconds, counting each listing in `listings`.
fn home_with_a_flatpak_listing(delay: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    emulator(
        home.path(),
        "bin/flatpak",
        &format!(
            "[ \"$1\" = ps ] && exit 0\n\
             case \"$2\" in --command=*)\n\
               /bin/sleep {delay}\n\
               echo x >> \"$HOME/listings\"\n\
               printf '%s\\n' '{{\"library\":\"/app/lib/libSDL3.so.0\",\"pads\":[]}}'\n\
               exit 0;;\n\
             esac\n\
             printf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 0\n"
        ),
    );
    let files = ".local/share/flatpak/app/dev.eden_emu.eden/current/active/files";
    write(
        home.path(),
        &format!("{files}/lib/libSDL3.so.0"),
        "not a library the host loads",
    );
    write(
        home.path(),
        &format!("{files}/share/metainfo/dev.eden_emu.eden.metainfo.xml"),
        "<component><id>dev.eden_emu.eden</id><releases><release version=\"0.2.1\"/></releases></component>",
    );
    write(
        home.path(),
        ".var/app/dev.eden_emu.eden/config/eden/qt-config.ini",
        "[Controls]\nplayer_0_connected=true\nplayer_0_connected\\default=false\n",
    );
    write(home.path(), ".config/emukeep/emulators/eden.toml", "");
    fs::create_dir_all(home.path().join("sys/class/input")).expect("no input devices");
    fs::create_dir_all(home.path().join("dev-input")).expect("an empty dev/input");
    home
}

fn launch_eden(home: &Path) -> Output {
    command(home)
        .env("PATH", home.join("bin"))
        .args(["launch", "eden", "--", "-g", "game.nsp"])
        .output()
        .expect("run emukeep")
}

/// The milliseconds the last launch in the log took before the start.
fn ready_after(log: &str) -> u128 {
    log.lines()
        .rev()
        .find_map(|line| line.split("ready to start after ").nth(1))
        .and_then(|rest| rest.split(" ms").next())
        .and_then(|ms| ms.parse().ok())
        .unwrap_or_else(|| panic!("no start in {log}"))
}

#[test]
fn pads_listed_in_a_flatpak_sandbox_stay_within_a_second_and_the_next_launch_reads_them_cached() {
    let _one = one_named_emulator_at_a_time();
    // A sandbox that takes 300 ms to list the pads, beside the 200 ms a real one took on a desktop.
    let home = home_with_a_flatpak_listing("0.3");

    let first = launch_eden(home.path());

    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let log = log(home.path());
    assert_eq!(
        read(home.path(), "listings"),
        "x\n",
        "listed once for the launch: {log}"
    );
    assert!(ready_after(&log) <= 1_000, "{log}");

    let second = launch_eden(home.path());

    assert_eq!(second.status.code(), Some(0), "{}", stderr(&second));
    let log = self::log(home.path());
    assert_eq!(
        read(home.path(), "listings"),
        "x\n",
        "the same pads are read from the cache: {log}"
    );
    assert!(ready_after(&log) <= 300, "{log}");
}

#[test]
fn a_sandbox_slower_than_the_budget_is_given_up_and_the_emulator_still_starts_within_it() {
    let _one = one_named_emulator_at_a_time();
    let home = home_with_a_flatpak_listing("5");

    let output = launch_eden(home.path());

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let log = log(home.path());
    assert!(ready_after(&log) <= 1_000, "{log}");
    assert_eq!(
        read(home.path(), "listings"),
        "",
        "the listing was stopped: {log}"
    );
    assert!(
        read(home.path(), "args").contains("game.nsp"),
        "it started: {log}"
    );
}

#[test]
fn an_unwritable_log_never_blocks_play() {
    let home = home();
    // A file where the log's folder would be.
    write(home.path(), ".local/state/emukeep", "not a folder");

    let output = launch(home.path(), &["game.iso"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(read(home.path(), "args"), "game.iso\n");
    assert!(
        stderr(&output).contains("cannot write"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_log_is_in_the_xdg_state_home_when_one_is_set() {
    let home = home();
    let state = home.path().join("elsewhere");

    command(home.path())
        .env("XDG_STATE_HOME", &state)
        .args(["launch", "demo", "--", "x"])
        .output()
        .expect("run emukeep");

    assert!(state.join("emukeep/launch.log").is_file());
    assert!(!home.path().join(".local/state/emukeep/launch.log").exists());
}

#[test]
fn the_work_before_the_start_stays_within_three_hundred_milliseconds_on_a_normal_launch() {
    let home = home();
    launch(home.path(), &[]);
    let _ = fs::remove_file(home.path().join(".local/state/emukeep/launch.log"));

    launch(home.path(), &["game.iso"]);

    let log = log(home.path());
    let ready = log
        .lines()
        .find_map(|line| line.split("ready to start after ").nth(1))
        .and_then(|rest| rest.split(" ms").next())
        .and_then(|ms| ms.parse::<u64>().ok())
        .unwrap_or_else(|| panic!("no readiness line in {log}"));
    assert!(ready < 300, "{ready} ms\n{log}");
    let _: PathBuf = home.path().into();
}

/// The emulators with a named adapter and the binary each is installed as, which a launch
/// starts from `PATH`.
const NAMED: [(&str, &str); 8] = [
    ("cemu", "Cemu"),
    ("eden", "eden"),
    ("dolphin", "dolphin-emu"),
    ("retroarch", "retroarch"),
    ("azahar", "azahar"),
    ("pcsx2", "pcsx2-qt"),
    ("duckstation", "duckstation-qt"),
    ("ryubing", "Ryujinx"),
];

/// The emulators the generic file adapter handles, which name their start command.
const GENERIC: [&str; 4] = ["rpcs3", "ppsspp", "shadps4", "primehack"];

#[test]
fn every_v1_emulator_is_started_by_its_own_install_or_declared_command() {
    let _one = one_named_emulator_at_a_time();
    for (name, binary) in NAMED {
        let home = tempfile::tempdir().expect("temp dir");
        emulator(
            home.path(),
            &format!("usr/bin/{binary}"),
            "printf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 0\n",
        );
        fs::create_dir_all(home.path().join("dev-input")).expect("an empty dev/input");

        let output = command(home.path())
            .env("PATH", home.path().join("usr/bin"))
            .args(["launch", name, "--", "-x", "game"])
            .output()
            .expect("run emukeep");

        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        assert_eq!(read(home.path(), "args"), "-x\ngame\n", "{name}");
    }
    for name in GENERIC {
        let home = tempfile::tempdir().expect("temp dir");
        emulator(
            home.path(),
            "bin/start",
            "printf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 0\n",
        );
        write(
            home.path(),
            &format!(".config/emukeep/emulators/{name}.toml"),
            "start = [\"~/bin/start\", \"--first\"]\n[paths]\n\"c.yml\" = { path = \"~/c.yml\", format = \"yaml\" }\n",
        );

        let output = command(home.path())
            .args(["launch", name, "--", "game"])
            .output()
            .expect("run emukeep");

        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        assert_eq!(read(home.path(), "args"), "--first\ngame\n", "{name}");
    }
}

#[test]
fn two_games_with_one_rom_glob_are_refused_by_apply_and_launch_starts_without_entries() {
    let _one = one_named_emulator_at_a_time();
    let home = tempfile::tempdir().expect("temp dir");
    emulator(
        home.path(),
        "usr/bin/eden",
        "printf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 0\n",
    );
    write(
        home.path(),
        ".config/emukeep/emulators/eden.toml",
        "[launch]\nargs = [\"--emulator\"]\n\
         [game.01007300020FA000.launch]\nrom = \"~/roms/*.nsp\"\nargs = [\"--one\"]\n\
         [game.0100ABCD00000000.launch]\nrom = \"~/roms/*.nsp\"\nargs = [\"--two\"]\n",
    );

    let applied = command(home.path())
        .env("PATH", home.path().join("usr/bin"))
        .args(["apply", "eden"])
        .output()
        .expect("run emukeep");
    let launched = command(home.path())
        .env("PATH", home.path().join("usr/bin"))
        .args(["launch", "eden", "--", "game.nsp"])
        .output()
        .expect("run emukeep");

    assert_eq!(applied.status.code(), Some(1));
    assert!(
        stderr(&applied).contains("the same ROM glob"),
        "{}",
        stderr(&applied)
    );
    assert_eq!(launched.status.code(), Some(0), "{}", stderr(&launched));
    assert_eq!(
        read(home.path(), "args"),
        "game.nsp\n",
        "no launch entries at all"
    );
    assert!(
        log(home.path()).contains("the same ROM glob"),
        "{}",
        log(home.path())
    );
}
