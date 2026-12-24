//! A Flatpak candidate on another runtime branch than the installed app's: the branch is installed
//! for real in the app's own installation unless the user said not to, and the probe runs on it
//! with `--runtime-version`.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host};
use emukeep_core::intent;
use emukeep_core::update::{self, Verdict};
use support::flatpak::FakeFlatpak;
use support::homes::Home;
use support::probe::{self, Machine};

const APP: &str = "org.azahar_emu.Azahar";
const COMMIT: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";
const WANTS: &str = "[\"qt-config.ini\".Layout]\nlayout_option = \"large\"\n";

struct Setup {
    home: Home,
    build: PathBuf,
    _intent: tempfile::TempDir,
    intent: intent::Intent,
    adapter: Box<dyn Adapter>,
}

/// An installed Azahar on runtime 6.8, and a candidate folder on `runtime`.
fn setup(runtime: &str) -> Setup {
    let home = Home::from_fixture("azahar-flatpak");
    home.deploy_flatpak(
        APP,
        "stable",
        COMMIT,
        &format!(
            "[Application]\nname={APP}\nruntime=org.kde.Platform/x86_64/6.8\ncommand=azahar\n"
        ),
    );
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir_all(dir.path().join("emulators")).expect("mkdir");
    fs::write(dir.path().join("emulators/azahar.toml"), WANTS).expect("write");
    let registry = AdapterRegistry::on(Host {
        flatpak_system: None,
        ..Host::at(home.path())
    });
    let loaded = intent::load(dir.path(), &registry).expect("the intent loads");
    let adapter = registry
        .adapter("azahar", &loaded.targets()["azahar"])
        .expect("an adapter");
    let build = home.path().join("candidate");
    fs::create_dir_all(build.join("files/share/metainfo")).expect("mkdir");
    fs::write(
        build.join("metadata"),
        format!("[Application]\nname={APP}\nruntime={runtime}\ncommand=azahar\n"),
    )
    .expect("write");
    fs::write(
        build.join(format!("files/share/metainfo/{APP}.metainfo.xml")),
        "<component><releases><release version=\"2900.0\" date=\"2026-12-01\"/></releases></component>",
    )
    .expect("write");
    Setup {
        home,
        build,
        _intent: dir,
        intent: loaded,
        adapter,
    }
}

fn run(
    setup: &Setup,
    machine: &std::rc::Rc<Machine>,
    flatpak: &FakeFlatpak,
    install_runtimes: bool,
) -> update::Report {
    run_candidate(
        setup,
        machine,
        flatpak,
        install_runtimes,
        &update::Candidate::local(&setup.build),
    )
}

fn run_candidate(
    setup: &Setup,
    machine: &std::rc::Rc<Machine>,
    flatpak: &FakeFlatpak,
    install_runtimes: bool,
    candidate: &update::Candidate,
) -> update::Report {
    let ports = probe::Ports(machine.clone());
    let env = |_: &str| None;
    let ok = || Ok(());
    update::check(
        &setup.intent,
        setup.adapter.as_ref(),
        &update::Request {
            target: "azahar",
            candidate,
            timeout: Duration::from_secs(60),
            home: setup.home.path(),
            env: &env,
            scratch: Path::new("/unused"),
            flatpak: &ok,
            install_runtimes,
            flathub: flatpak,
        },
        &update::Ports {
            launcher: &ports,
            watcher: &ports,
            clock: &ports,
            interrupted: &|| false,
        },
    )
}

fn run_args(machine: &Machine) -> String {
    machine.launches.borrow()[0].args.join(" ")
}

#[test]
fn a_candidate_on_the_installed_runtime_branch_runs_on_it_and_asks_flatpak_nothing() {
    let setup = setup("org.kde.Platform/x86_64/6.8");
    let machine = Machine::new(|_| {});
    let flatpak = FakeFlatpak::default();

    let report = run(&setup, &machine, &flatpak, true);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert!(!run_args(&machine).contains("--runtime-version"));
    assert!(flatpak.calls.borrow().is_empty(), "{:?}", flatpak.calls);
}

#[test]
fn a_runtime_branch_that_is_installed_somewhere_is_used_as_it_is() {
    let setup = setup("org.kde.Platform/x86_64/6.9");
    let machine = Machine::new(|_| {});
    let flatpak = FakeFlatpak::default();
    flatpak
        .installed
        .borrow_mut()
        .push("org.kde.Platform/x86_64/6.9".to_owned());

    let report = run(&setup, &machine, &flatpak, true);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert!(
        run_args(&machine).contains("--runtime-version=6.9"),
        "{}",
        run_args(&machine)
    );
    assert!(flatpak.calls_of("install_runtime").is_empty());
}

#[test]
fn a_runtime_branch_that_is_not_installed_is_installed_in_the_apps_own_installation_and_the_report_says_so()
 {
    let setup = setup("org.kde.Platform/x86_64/6.9");
    let machine = Machine::new(|_| {});
    let flatpak = FakeFlatpak::default();

    let report = run(&setup, &machine, &flatpak, true);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert_eq!(
        flatpak.calls_of("install_runtime"),
        ["install_runtime --user flathub org.kde.Platform/x86_64/6.9"]
    );
    assert!(
        run_args(&machine).contains("--runtime-version=6.9"),
        "{}",
        run_args(&machine)
    );
    let note = report
        .notes
        .iter()
        .find(|note| note.contains("org.kde.Platform//6.9"))
        .unwrap_or_else(|| panic!("{:?}", report.notes));
    assert!(
        note.contains("413.3 MB") && note.contains("user installation"),
        "{note}"
    );
}

#[test]
fn with_no_runtime_install_the_probe_is_inconclusive_naming_the_branch_and_its_size_and_installs_nothing()
 {
    let setup = setup("org.kde.Platform/x86_64/6.9");
    let machine = Machine::new(|_| {});
    let flatpak = FakeFlatpak::default();

    let report = run(&setup, &machine, &flatpak, false);

    let Verdict::Inconclusive(why) = &report.verdict else {
        panic!("{}", report.text());
    };
    assert!(
        why.contains("org.kde.Platform//6.9") && why.contains("413.3 MB"),
        "{why}"
    );
    assert!(why.contains("--no-runtime-install"), "{why}");
    assert_eq!(report.exit_code(), 2);
    assert!(flatpak.calls_of("install_runtime").is_empty());
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn a_runtime_install_that_fails_is_inconclusive_and_nothing_is_started() {
    let setup = setup("org.kde.Platform/x86_64/6.9");
    let machine = Machine::new(|_| {});
    let flatpak = FakeFlatpak::default().failing("install_runtime", "polkit: not authorized");

    let report = run(&setup, &machine, &flatpak, true);

    let Verdict::Inconclusive(why) = &report.verdict else {
        panic!("{}", report.text());
    };
    assert!(
        why.contains("could not be installed") && why.contains("polkit"),
        "{why}"
    );
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn a_candidate_that_moves_to_another_runtime_than_the_installed_ones_is_inconclusive() {
    let setup = setup("org.freedesktop.Platform/x86_64/24.08");
    let machine = Machine::new(|_| {});
    let flatpak = FakeFlatpak::default();

    let report = run(&setup, &machine, &flatpak, true);

    let Verdict::Inconclusive(why) = &report.verdict else {
        panic!("{}", report.text());
    };
    assert!(
        why.contains("org.freedesktop.Platform") && why.contains("org.kde.Platform"),
        "{why}"
    );
    assert!(flatpak.calls_of("install_runtime").is_empty());
}

#[test]
fn the_report_names_the_installed_commit_and_the_candidate_commit_beside_the_versions() {
    let setup = setup("org.kde.Platform/x86_64/6.8");
    let machine = Machine::new(|_| {});
    let candidate = update::Candidate {
        commit: Some("27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67".to_owned()),
        ..update::Candidate::local(&setup.build)
    };

    let report = run_candidate(&setup, &machine, &FakeFlatpak::default(), true, &candidate);

    assert_eq!(report.builds.installed_commit.as_deref(), Some(COMMIT));
    assert_eq!(
        report.builds.candidate_commit.as_deref(),
        candidate.commit.as_deref()
    );
    assert!(
        report.text().contains("(commit d9d4e09)"),
        "{}",
        report.text()
    );
    assert!(report.json().contains(COMMIT));
}

#[test]
fn a_flathub_candidate_is_compared_with_the_install_in_the_installation_it_was_pulled_into() {
    let setup = setup("org.kde.Platform/x86_64/6.8");
    let machine = Machine::new(|_| {});
    let user = update::Candidate {
        installation: Some(emukeep_core::adapters::Installation::User),
        ..update::Candidate::local(&setup.build)
    };
    let system = update::Candidate {
        installation: Some(emukeep_core::adapters::Installation::System),
        ..update::Candidate::local(&setup.build)
    };

    let followed = run_candidate(&setup, &machine, &FakeFlatpak::default(), true, &user);
    let elsewhere = run_candidate(&setup, &machine, &FakeFlatpak::default(), true, &system);

    assert_eq!(followed.builds.installed_commit.as_deref(), Some(COMMIT));
    assert!(
        matches!(&elsewhere.verdict, Verdict::Refused(why) if why.contains("no Flatpak install in the system installation")),
        "{:?}",
        elsewhere.verdict
    );
}
