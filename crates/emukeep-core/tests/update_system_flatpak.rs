//! The real Flatpak port, against scripts that stand in for `flatpak` and `ostree`: what it runs,
//! what it reads from the answers, and that every wait is capped and can be interrupted.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use emukeep_core::adapters::Installation;
use emukeep_core::update::{Flatpak, Lookup, SystemFlatpak, Waits};

const REF: &str = "app/org.DolphinEmu.dolphin-emu/x86_64/stable";
const TIP: &str = "27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67";

/// An executable script. Commands inside it are called by absolute path: a script under a test's
/// own PATH loses `sleep` and `cat` silently.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    emukeep_testkit::write_executable(&path, format!("#!/bin/sh\n{body}\n"));
    path
}

/// A `flatpak` that logs what it was run with and answers `reply`.
fn logging(dir: &Path, reply: &str) -> (PathBuf, PathBuf) {
    let log = dir.join("log");
    let body = format!(
        "printf '%s|%s\\n' \"$LC_ALL\" \"$*\" >> {}\n{reply}",
        log.display()
    );
    (script(dir, "flatpak", &body), log)
}

fn logged(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

const INFO: &str = "/bin/cat <<'EOF'\nDolphin\n\n Download Size: 22.1 MB\n       Runtime: org.kde.Platform/x86_64/6.11\n\n        Commit: 27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67\nEOF";

fn system<'a>(
    flatpak: &Path,
    waits: Waits,
    interrupted: &'a dyn Fn() -> bool,
) -> SystemFlatpak<'a> {
    SystemFlatpak::at(flatpak, "/nonexistent/ostree", waits, interrupted)
}

#[test]
fn the_remote_is_asked_for_the_ref_in_the_installation_in_the_c_locale_and_its_commit_and_runtime_are_read()
 {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, log) = logging(dir.path(), INFO);
    let port = system(&flatpak, Waits::default(), &|| false);

    let remote = port
        .remote_info(Installation::System, "flathub", REF, Some(TIP))
        .expect("an answer");

    assert_eq!(remote.commit, TIP);
    assert_eq!(
        remote.runtime.as_deref(),
        Some("org.kde.Platform/x86_64/6.11")
    );
    assert_eq!(
        logged(&log),
        [format!(
            "C|remote-info --system flathub {REF} --commit={TIP}"
        )]
    );
}

#[test]
fn a_commit_flathub_answers_404_for_is_missing_and_another_failure_is_not() {
    let dir = tempfile::tempdir().expect("dir");
    let (gone, _) = logging(
        dir.path(),
        "echo 'error: Server returned status 404' >&2; exit 1",
    );
    let other = dir.path().join("other");
    fs::create_dir(&other).expect("mkdir");
    let (broken, _) = logging(&other, "echo 'error: Could not resolve host' >&2; exit 1");

    let missing = system(&gone, Waits::default(), &|| false)
        .remote_info(Installation::User, "flathub", REF, Some(TIP))
        .expect_err("no commit");
    let failed = system(&broken, Waits::default(), &|| false)
        .remote_info(Installation::User, "flathub", REF, None)
        .expect_err("no network");

    assert!(matches!(missing, Lookup::Missing(_)), "{missing:?}");
    assert!(
        matches!(&failed, Lookup::Failed(why) if why.contains("resolve host")),
        "{failed:?}"
    );
}

#[test]
fn a_pull_is_an_update_that_does_not_deploy_and_asks_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, log) = logging(dir.path(), "");

    system(&flatpak, Waits::default(), &|| false)
        .pull(Installation::User, REF, TIP)
        .expect("pulled");

    assert_eq!(
        logged(&log),
        [format!(
            "C|update --user --noninteractive --no-deploy --commit={TIP} {REF}"
        )]
    );
}

#[test]
fn a_deploy_updates_the_installation_to_the_probed_commit_and_asks_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, log) = logging(dir.path(), "");

    system(&flatpak, Waits::default(), &|| false)
        .deploy(Installation::System, REF, TIP)
        .expect("deployed");

    assert_eq!(
        logged(&log),
        [format!(
            "C|update --system --noninteractive --assumeyes --commit={TIP} {REF}"
        )]
    );
}

#[test]
fn a_deploy_that_went_well_did_so_whatever_flatpak_printed() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, _) = logging(dir.path(), "printf '\\377\\n'");

    let deployed =
        system(&flatpak, Waits::default(), &|| false).deploy(Installation::User, REF, TIP);

    assert_eq!(deployed, Ok(()));
}

#[test]
fn a_deploy_polkit_refuses_is_the_error_with_what_flatpak_said() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, _) = logging(
        dir.path(),
        "echo 'error: Flatpak system operation Deploy not allowed for user' >&2; exit 1",
    );

    let why = system(&flatpak, Waits::default(), &|| false)
        .deploy(Installation::System, REF, TIP)
        .expect_err("refused");

    assert!(why.contains("not allowed for user"), "{why}");
}

#[test]
fn a_runtime_is_installed_in_the_installation_with_no_prompt_and_a_refusal_is_the_error() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, log) = logging(dir.path(), "");
    let (refusing, _) = {
        let other = dir.path().join("refusing");
        fs::create_dir(&other).expect("mkdir");
        logging(
            &other,
            "echo 'error: Flatpak system operation Configure not allowed for user' >&2; exit 1",
        )
    };

    system(&flatpak, Waits::default(), &|| false)
        .install_runtime(
            Installation::System,
            "flathub",
            "org.kde.Platform/x86_64/6.9",
        )
        .expect("installed");
    let refused = system(&refusing, Waits::default(), &|| false)
        .install_runtime(
            Installation::System,
            "flathub",
            "org.kde.Platform/x86_64/6.9",
        )
        .expect_err("not allowed");

    assert_eq!(
        logged(&log),
        ["C|install --noninteractive --system flathub runtime/org.kde.Platform/x86_64/6.9"]
    );
    assert!(refused.contains("not allowed for user"), "{refused}");
}

#[test]
fn a_runtime_is_installed_when_flatpak_info_finds_it_and_not_when_it_says_so() {
    let dir = tempfile::tempdir().expect("dir");
    let (found, _) = logging(dir.path(), "");
    let other = dir.path().join("none");
    fs::create_dir(&other).expect("mkdir");
    let (none, _) = logging(
        &other,
        "echo 'error: org.kde.Platform/x86_64/6.4 not installed' >&2; exit 1",
    );

    let yes =
        system(&found, Waits::default(), &|| false).has_runtime("org.kde.Platform/x86_64/6.10");
    let no = system(&none, Waits::default(), &|| false).has_runtime("org.kde.Platform/x86_64/6.4");

    assert_eq!(yes, Ok(true));
    assert_eq!(no, Ok(false));
}

#[test]
fn a_runtimes_download_size_is_read_from_the_remote() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, log) = logging(
        dir.path(),
        "/bin/cat <<'EOF'\nKDE Platform\n Download Size: 413.3 MB\nInstalled Size: 1.1 GB\nEOF",
    );

    let size = system(&flatpak, Waits::default(), &|| false).runtime_download(
        Installation::User,
        "flathub",
        "org.kde.Platform/x86_64/6.11",
    );

    assert_eq!(size, Ok(413_300_000));
    assert_eq!(
        logged(&log),
        ["C|remote-info --user flathub runtime/org.kde.Platform/x86_64/6.11"]
    );
}

#[test]
fn a_checkout_is_ostrees_with_the_hard_link_flag_of_the_whole_commit() {
    let dir = tempfile::tempdir().expect("dir");
    let log = dir.path().join("log");
    let ostree = script(
        dir.path(),
        "ostree",
        &format!("printf '%s\\n' \"$*\" >> {}", log.display()),
    );
    let port = SystemFlatpak::at("/nonexistent/flatpak", &ostree, Waits::default(), &|| false);

    port.checkout(Path::new("/repo"), TIP, Path::new("/cache/x"))
        .expect("checked out");

    assert_eq!(
        logged(&log),
        [format!("--repo=/repo checkout -U {TIP} /cache/x")]
    );
}

/// A `flatpak` that takes 30 s over anything.
fn slow(dir: &Path) -> PathBuf {
    script(dir, "flatpak", "/bin/sleep 30")
}

#[test]
fn asking_the_remote_and_pulling_are_capped_and_a_slow_flathub_is_an_error_not_a_hang() {
    let dir = tempfile::tempdir().expect("dir");
    let flatpak = slow(dir.path());
    let waits = Waits {
        ask: Duration::from_millis(300),
        pull: Duration::from_millis(300),
        ..Waits::default()
    };
    let port = system(&flatpak, waits, &|| false);
    let began = Instant::now();

    let asked = port.remote_info(Installation::User, "flathub", REF, None);
    let pulled = port.pull(Installation::User, REF, TIP);

    assert!(
        matches!(&asked, Err(Lookup::Failed(why)) if why.contains("did not finish within")),
        "{asked:?}"
    );
    assert!(
        pulled
            .expect_err("capped")
            .contains("did not finish within")
    );
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "took {:?}: the cap did not hold",
        began.elapsed()
    );
}

#[test]
fn an_interruption_stops_the_call_and_kills_what_it_started() {
    let dir = tempfile::tempdir().expect("dir");
    let pid = dir.path().join("pid");
    let flatpak = script(
        dir.path(),
        "flatpak",
        &format!("echo $$ > {}\n/bin/sleep 30 &\nwait", pid.display()),
    );
    let began = Instant::now();
    let interrupted = || pid.exists() && began.elapsed() > Duration::from_millis(300);
    let port = system(&flatpak, Waits::default(), &interrupted);

    let pulled = port.pull(Installation::User, REF, TIP);

    assert!(pulled.expect_err("stopped").contains("interrupted"));
    assert!(began.elapsed() < Duration::from_secs(5));
    let pid = fs::read_to_string(&pid).expect("a pid");
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        !Path::new("/proc").join(pid.trim()).exists(),
        "the script was left running"
    );
}

#[test]
fn the_installed_apps_are_listed_by_their_refs_in_one_installation() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, log) = logging(
        dir.path(),
        "printf 'org.DolphinEmu.dolphin-emu/x86_64/stable\\ncom.google.Chrome/x86_64/beta\\n'",
    );

    let apps = system(&flatpak, Waits::default(), &|| false).installed_apps(Installation::System);

    assert_eq!(
        apps,
        Ok(Some(vec![
            REF.to_owned(),
            "app/com.google.Chrome/x86_64/beta".to_owned(),
        ]))
    );
    assert_eq!(logged(&log), ["C|list --system --app --columns=ref"]);
}

#[test]
fn an_installation_with_no_app_lists_nothing_and_no_flatpak_is_no_error() {
    let dir = tempfile::tempdir().expect("dir");
    let (flatpak, _) = logging(dir.path(), "exit 0");
    let absent = dir.path().join("absent");

    let none = system(&flatpak, Waits::default(), &|| false).installed_apps(Installation::User);
    let no_flatpak =
        system(&absent, Waits::default(), &|| false).installed_apps(Installation::User);

    assert_eq!(none, Ok(Some(Vec::new())));
    assert_eq!(no_flatpak, Ok(None));
}

#[test]
fn a_listing_that_fails_or_cannot_be_read_whole_is_an_error() {
    let good = "printf 'com.google.Chrome/x86_64/stable\\n'";
    for (what, reply) in [
        (
            "fails after a line",
            format!("{good}\necho boom >&2; exit 1"),
        ),
        ("not a ref", format!("{good}\necho 'Looking for matches'")),
        (
            "an empty part",
            "echo 'com.google.Chrome//stable'".to_owned(),
        ),
        (
            "a space",
            "echo 'com.google.Chrome/x86_64/stable user'".to_owned(),
        ),
        ("not UTF-8", format!("{good}\nprintf '\\377\\n'")),
    ] {
        let dir = tempfile::tempdir().expect("dir");
        let (flatpak, _) = logging(dir.path(), &reply);

        let apps = system(&flatpak, Waits::default(), &|| false).installed_apps(Installation::User);

        assert!(apps.is_err(), "{what}: {apps:?}");
    }
}
