//! The `ExecStart` that `docs/update.md` gives for the Flatpaks emukeep does not update, run as
//! systemd would run it, with the built emukeep and a stand-in `flatpak`: it updates the listed
//! refs and nothing else. The stand-in calls external commands by absolute path: a script under a
//! fixture PATH loses them silently.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

/// The command of the documented service, with what systemd does to a line undone: a line ending
/// in a backslash is joined to the next, `%h` is the home, `%%` is `%` and `$$` is `$`. A lone
/// `%` or `$`, which systemd would expand itself, is refused.
fn documented_script(home: &Path) -> String {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/update.md");
    let page = fs::read_to_string(page).expect("read docs/update.md");
    let joined = page.replace("\\\n", " ");
    let lines: Vec<&str> = joined
        .lines()
        .filter_map(|line| line.strip_prefix("ExecStart="))
        .collect();
    let [line] = lines.as_slice() else {
        panic!("docs/update.md gives one ExecStart: {lines:?}");
    };
    let quoted = line
        .strip_prefix("/bin/sh -c '")
        .and_then(|rest| rest.strip_suffix('\''))
        .expect("the command is one quoted shell script");
    assert!(
        !quoted.contains(['\'', '\\']),
        "systemd would unquote or unescape this: {quoted}"
    );
    let mut script = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        match c {
            '$' => {
                assert_eq!(chars.next(), Some('$'), "a lone $ in {quoted}");
                script.push('$');
            }
            '%' => match chars.next() {
                Some('%') => script.push('%'),
                Some('h') => script.push_str(&home.display().to_string()),
                other => panic!("the specifier %{other:?} in {quoted}"),
            },
            c => script.push(c),
        }
    }
    script
}

/// Runs the documented command on a home whose `flatpak` lists with `list` in the user
/// installation and `system` in the system one, and fails an update of a ref that holds `broken`:
/// its exit code, and the updates it ran.
fn run(list: &str, system: &str) -> (Option<i32>, Vec<String>) {
    let home = tempfile::tempdir().expect("temp dir");
    let at = |relative: &str| home.path().join(relative);
    for folder in [".config/emukeep", ".local/bin", "usr/bin"] {
        fs::create_dir_all(at(folder)).expect("mkdir");
    }
    symlink(env!("CARGO_BIN_EXE_emukeep"), at(".local/bin/emukeep")).expect("link emukeep");
    let log = at("updates.log");
    emukeep_testkit::write_executable(
        &at("usr/bin/flatpak"),
        format!(
            "#!/bin/sh\n\
             case \"$1 $2\" in\n\
               'list --user') {list};;\n\
               'list --system') {system};;\n\
               'update '*) printf '%s\\n' \"$*\" >> {log}\n\
                 /bin/cat >/dev/null\n\
                 case \"$*\" in *broken*) exit 1;; esac;;\n\
               *) printf '%s\\n' \"$*\" >> {log}; exit 1;;\n\
             esac\n",
            log = log.display(),
        ),
    );
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(documented_script(home.path()))
        .env_clear()
        .env("HOME", home.path())
        .env("PATH", at("usr/bin"))
        .env("FLATPAK_SYSTEM_DIR", at("system-flatpak"))
        .status()
        .expect("run the command");
    let updates = fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    (status.code(), updates)
}

const BROWSER: &str = "printf 'com.google.Chrome/x86_64/stable\\n'";
const PLAYER: &str = "printf 'org.jellyfin.JellyfinDesktop/x86_64/stable\\n'";

#[test]
fn each_listed_ref_is_updated_in_its_installation_and_nothing_else_is() {
    let (code, updates) = run(BROWSER, PLAYER);

    assert_eq!(code, Some(0));
    assert_eq!(
        updates,
        [
            "update --user --noninteractive app/com.google.Chrome/x86_64/stable",
            "update --system --noninteractive app/org.jellyfin.JellyfinDesktop/x86_64/stable",
        ]
    );
}

#[test]
fn one_app_that_fails_does_not_stop_the_others_and_fails_the_unit() {
    let (code, updates) = run("printf 'org.a.broken/x86_64/stable\\n'", PLAYER);

    assert_eq!(code, Some(1));
    assert_eq!(updates.len(), 2, "{updates:?}");
}

#[test]
fn an_empty_list_updates_nothing() {
    let (code, updates) = run(":", ":");

    assert_eq!(code, Some(0));
    assert_eq!(updates, Vec::<String>::new());
}

#[test]
fn a_list_that_fails_updates_nothing_and_fails_the_unit() {
    let (code, updates) = run(BROWSER, "exit 1");

    assert_eq!(code, Some(1));
    assert_eq!(updates, Vec::<String>::new());
}
