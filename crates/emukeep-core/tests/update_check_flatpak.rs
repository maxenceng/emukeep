//! A probe of a Flatpak build: it is run with `flatpak run --app-path`, its scratch is inside the
//! app's own folder, the redirect is proved in the sandbox before the emulator is started, and the
//! user's files are as they were.

mod support;

use std::fs;
use std::path::Path;
use std::time::Duration;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host};
use emukeep_core::intent;
use emukeep_core::update::{self, Verdict};
use support::homes::Home;
use support::probe::{self, Machine};

const APP: &str = "org.azahar_emu.Azahar";
const WANTS: &str = "[\"qt-config.ini\".Layout]\nlayout_option = \"large\"\n";

struct Setup {
    home: Home,
    build: std::path::PathBuf,
    _intent: tempfile::TempDir,
    intent: intent::Intent,
    adapter: Box<dyn Adapter>,
}

fn setup() -> Setup {
    let home = Home::from_fixture("azahar-flatpak");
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
        format!("[Application]\nname={APP}\nruntime=org.kde.Platform/x86_64/6.9\ncommand=azahar\n"),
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

fn run(setup: &Setup, machine: &std::rc::Rc<Machine>) -> update::Report {
    let ports = probe::Ports(machine.clone());
    let env = |_: &str| None;
    let flatpak = || Ok(());
    let scratch = Path::new("/unused");
    update::check(
        &setup.intent,
        setup.adapter.as_ref(),
        &update::Request {
            target: "azahar",
            candidate: &update::Candidate {
                path: setup.build.clone(),
                source: "a build given with --build".to_owned(),
                tag: None,
                commit: None,
                installation: None,
            },
            timeout: Duration::from_secs(60),
            home: setup.home.path(),
            env: &env,
            scratch,
            flatpak: &flatpak,
            install_runtimes: true,
            flathub: &support::flatpak::FakeFlatpak::default(),
        },
        &update::Ports {
            launcher: &ports,
            watcher: &ports,
            clock: &ports,
            interrupted: &|| false,
        },
    )
}

#[test]
fn a_flatpak_build_is_run_by_its_app_folder_with_the_scratch_inside_the_apps_own_folder() {
    let setup = setup();
    let before = support::doctor::snapshot(setup.home.path());
    let machine = Machine::new(|_| {});

    let report = run(&setup, &machine);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    let launch = machine.launches.borrow()[0].clone();
    assert_eq!(launch.program.to_str(), Some("flatpak"));
    assert_eq!(launch.flatpak_app.as_deref(), Some(APP));
    let args = launch.args.join(" ");
    assert!(
        args.contains(&format!(
            "--app-path={}",
            setup.build.join("files").display()
        )),
        "{args}"
    );
    assert!(
        args.contains("--nofilesystem=host") && args.contains("--nofilesystem=home"),
        "{args}"
    );
    // Flatpak sets the XDG folders after `--env`, so they go to `env` inside the sandbox, which
    // then runs the app's own command.
    assert!(args.contains("--command=env"), "{args}");
    assert!(!args.contains("--env=XDG_"), "{args}");
    assert_eq!(probe::flatpak_command(&launch).as_deref(), Some("azahar"));
    let scratch = setup
        .home
        .path()
        .join(format!(".var/app/{APP}/emukeep-scratch"));
    let vars = probe::variables(&launch);
    for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
        assert!(
            vars[name].starts_with(scratch.to_str().expect("utf-8")),
            "{name} is {}",
            vars[name]
        );
    }
    assert_eq!(
        support::doctor::snapshot(setup.home.path()),
        before,
        "the real home is byte-identical, the scratch removed"
    );
}

#[test]
fn a_sandbox_that_does_not_redirect_stops_the_probe_before_the_emulator_is_started() {
    let setup = setup();
    let machine = Machine::new(|_| {});
    *machine.sandbox.borrow_mut() =
        Some(vec![Some("/the/real/config".to_owned()), None, None, None]);

    let report = run(&setup, &machine);

    assert!(
        matches!(&report.verdict, Verdict::Inconclusive(why) if why.contains("does not redirect")),
        "{report:?}"
    );
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn a_flatpak_that_is_too_old_refuses_a_flatpak_build_and_nothing_is_probed() {
    let setup = setup();
    let machine = Machine::new(|_| {});
    let ports = probe::Ports(machine.clone());
    let env = |_: &str| None;
    let too_old = || Err("a Flatpak build needs Flatpak 1.14.10 or newer".to_owned());

    let report = update::check(
        &setup.intent,
        setup.adapter.as_ref(),
        &update::Request {
            target: "azahar",
            candidate: &update::Candidate {
                path: setup.build.clone(),
                source: "x".to_owned(),
                tag: None,
                commit: None,
                installation: None,
            },
            timeout: Duration::from_secs(60),
            home: setup.home.path(),
            env: &env,
            scratch: Path::new("/unused"),
            flatpak: &too_old,
            install_runtimes: true,
            flathub: &support::flatpak::FakeFlatpak::default(),
        },
        &update::Ports {
            launcher: &ports,
            watcher: &ports,
            clock: &ports,
            interrupted: &|| false,
        },
    );

    assert_eq!(report.exit_code(), 3);
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn ryubings_flatpak_is_refused_naming_why_and_nothing_is_probed() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = Home::from_fixture("ryubing-flatpak");
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir_all(dir.path().join("emulators")).expect("mkdir");
    fs::write(
        dir.path().join("emulators/ryubing.toml"),
        "[\"Config.json\"]\nres_scale = 2\n",
    )
    .expect("write");
    let registry = AdapterRegistry::on(Host {
        flatpak_system: None,
        ..Host::at(home.path())
    });
    let loaded = intent::load(dir.path(), &registry).expect("the intent loads");
    let adapter = registry
        .adapter("ryubing", &loaded.targets()["ryubing"])
        .expect("an adapter");
    let build = home.path().join("publish");
    fs::create_dir_all(&build).expect("mkdir");
    fs::write(
        build.join("Ryujinx"),
        support::ryubing::binary("1.4.15+5716537"),
    )
    .expect("write");
    fs::set_permissions(build.join("Ryujinx"), fs::Permissions::from_mode(0o755)).expect("chmod");
    let machine = Machine::new(|_| {});
    let ports = probe::Ports(machine.clone());
    let env = |_: &str| None;
    let flatpak = || Ok(());

    let report = update::check(
        &loaded,
        adapter.as_ref(),
        &update::Request {
            target: "ryubing",
            candidate: &update::Candidate {
                path: build.clone(),
                source: "x".to_owned(),
                tag: None,
                commit: None,
                installation: None,
            },
            timeout: Duration::from_secs(60),
            home: home.path(),
            env: &env,
            scratch: Path::new("/unused"),
            flatpak: &flatpak,
            install_runtimes: true,
            flathub: &support::flatpak::FakeFlatpak::default(),
        },
        &update::Ports {
            launcher: &ports,
            watcher: &ports,
            clock: &ports,
            interrupted: &|| false,
        },
    );

    assert!(
        matches!(&report.verdict, Verdict::Refused(why) if why.contains("Flatpak")),
        "{report:?}"
    );
    assert!(machine.launches.borrow().is_empty());
}
