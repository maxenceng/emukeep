//! `emukeep check-update --candidate` run as a binary on a Dolphin installed as a Flatpak, with a
//! `flatpak` and an `ostree` that stand in for Flathub: what is asked of them, what is refused or
//! inconclusive, and that the checkout is gone and the installed commit untouched afterwards.
//! Their commands are called by absolute path: a script under a fixture PATH loses `cat` and
//! `mkdir` silently.

use std::fs;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;
use std::process::{Command, Output};

const APP: &str = "org.DolphinEmu.dolphin-emu";
const INSTALLED: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";
const TIP: &str = "27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67";

fn write(home: &Path, relative: &str, text: &str) {
    let path = home.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, text).expect("write a file");
}

fn script(home: &Path, name: &str, body: &str) {
    write(
        home,
        &format!("usr/bin/{name}"),
        &format!("#!/bin/sh\n{body}\n"),
    );
    fs::set_permissions(
        home.join("usr/bin").join(name),
        fs::Permissions::from_mode(0o755),
    )
    .expect("chmod");
}

/// A home with Dolphin deployed as Flatpak leaves it, an intent with no entries (so a candidate
/// that is obtained is judged without starting a build), and a Flathub whose `remote-info` says
/// `remote`.
fn home(remote: &str, flatpak_ends_with: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temp dir");
    let root = home.path().join(".local/share/flatpak/app").join(APP);
    let deployment = root.join("x86_64/stable").join(INSTALLED);
    fs::create_dir_all(deployment.join("files/share/metainfo")).expect("mkdir");
    fs::write(
        deployment
            .join("files/share/metainfo")
            .join(format!("{APP}.metainfo.xml")),
        "<releases><release version=\"2609b\"/></releases>",
    )
    .expect("write");
    fs::write(
        deployment.join("metadata"),
        format!("[Application]\nname={APP}\nruntime=org.kde.Platform/x86_64/6.11\ncommand=dolphin-emu-wrapper\n"),
    )
    .expect("write");
    symlink(INSTALLED, root.join("x86_64/stable/active")).expect("link");
    symlink("x86_64/stable", root.join("current")).expect("link");
    write(home.path(), ".config/emukeep/emulators/dolphin.toml", "");
    write(
        home.path(),
        &format!(".var/app/{APP}/config/dolphin-emu/Dolphin.ini"),
        "[Core]\n",
    );
    let log = home.path().join("calls.log");
    script(
        home.path(),
        "flatpak",
        &format!(
            "printf '%s\\n' \"$*\" >> {log}\n\
             case \"$1\" in\n\
               --version) echo 'Flatpak 1.18.6';;\n\
               remote-info) {remote}\n;;\n\
               info) exit 0;;\n\
               update) {ends}\n;;\n\
               *) exit 1;;\n\
             esac",
            log = log.display(),
            ends = flatpak_ends_with,
        ),
    );
    script(
        home.path(),
        "ostree",
        &format!(
            "printf 'ostree %s\\n' \"$*\" >> {log}\n\
             [ \"$1\" = --version ] && exit 0\n\
             for last; do :; done\n\
             /bin/mkdir -p \"$last/files/share/metainfo\"\n\
             printf '[Application]\\nname={APP}\\nruntime=org.kde.Platform/x86_64/6.11\\ncommand=dolphin-emu-wrapper\\n' > \"$last/metadata\"\n\
             printf '<releases><release version=\"2609b\"/></releases>' > \"$last/files/share/metainfo/{APP}.metainfo.xml\"",
            log = log.display(),
        ),
    );
    script(home.path(), "gamescope", "echo 'backend headless'");
    home
}

fn tip(commit: &str) -> String {
    format!(
        "/bin/cat <<'EOF'\n Download Size: 22.1 MB\n       Runtime: org.kde.Platform/x86_64/6.11\n\n        Commit: {commit}\nEOF"
    )
}

fn check_update(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("usr/bin"))
        .env("FLATPAK_SYSTEM_DIR", home.join("var/lib/flatpak"))
        .arg("check-update")
        .args(args)
        .output()
        .expect("run emukeep")
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn calls(home: &Path) -> Vec<String> {
    fs::read_to_string(home.join("calls.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_tip_that_is_the_installed_commit_exits_3_and_pulls_nothing() {
    let home = home(&tip(INSTALLED), "exit 0");

    let output = check_update(home.path(), &["dolphin", "--candidate"]);

    assert_eq!(output.status.code(), Some(3), "{}", text(&output));
    assert!(
        text(&output).contains(&format!(
            "nothing to probe: {INSTALLED} is the installed commit"
        )),
        "{}",
        text(&output)
    );
    assert!(
        !calls(home.path())
            .iter()
            .any(|call| call.starts_with("update") || call.starts_with("ostree --repo"))
    );
}

#[test]
fn a_flathub_that_cannot_be_reached_exits_2_naming_flathub() {
    let home = home("echo 'error: Could not resolve host' >&2; exit 1", "exit 0");

    let output = check_update(home.path(), &["dolphin", "--candidate"]);

    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(
        text(&output).contains("Flathub cannot be reached"),
        "{}",
        text(&output)
    );
}

#[test]
fn a_polkit_refusal_of_the_pull_exits_2_and_a_new_commit_is_pulled_then_checked_out_then_deleted() {
    let refusing = home(
        &tip(TIP),
        "echo 'error: Flatpak system operation Configure not allowed for user' >&2; exit 1",
    );
    let output = check_update(refusing.path(), &["dolphin", "--candidate"]);
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(text(&output).contains("not allowed"), "{}", text(&output));

    let home = home(&tip(TIP), "exit 0");
    let output = check_update(home.path(), &["dolphin", "--candidate", "--json"]);

    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let json = text(&output);
    assert!(
        json.contains(&format!("\"candidate_commit\": \"{TIP}\"")),
        "{json}"
    );
    assert!(
        json.contains(&format!("\"installed_commit\": \"{INSTALLED}\"")),
        "{json}"
    );
    let calls = calls(home.path());
    assert!(
        calls.contains(&format!(
            "update --user --noninteractive --no-deploy --commit={TIP} app/{APP}/x86_64/stable"
        )),
        "{calls:?}"
    );
    let checkout = home
        .path()
        .join(".cache/emukeep/candidates/dolphin")
        .join(TIP);
    assert!(
        calls.contains(&format!(
            "ostree --repo={} checkout -U {TIP} {}",
            home.path().join(".local/share/flatpak/repo").display(),
            checkout.display()
        )),
        "{calls:?}"
    );
    assert!(
        !checkout.exists()
            && !home
                .path()
                .join(".cache/emukeep/candidates/dolphin")
                .exists()
    );
    assert_eq!(
        fs::read_link(home.path().join(format!(
            ".local/share/flatpak/app/{APP}/x86_64/stable/active"
        )))
        .expect("a link"),
        Path::new(INSTALLED)
    );
}
