//! A probe of Eden on a fixture home: the scratch is what the build is given, the report says what
//! became of each entry, and the user's own files are as they were whatever happened.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host};
use emukeep_core::intent;
use emukeep_core::update::{self, Class, Verdict};
use support::homes::Home;
use support::probe::{self, Machine};

const CONFIG: &str = ".config/eden/qt-config.ini";

struct Probe {
    home: Home,
    build: PathBuf,
    scratch: tempfile::TempDir,
    _intent: tempfile::TempDir,
    intent: intent::Intent,
    adapter: Box<dyn Adapter>,
}

fn probe(toml: &str, version: &str) -> Probe {
    probe_in(toml, version, &|_| None)
}

/// [`probe`], on a machine whose variables, given the home, are `env`'s.
fn probe_in(toml: &str, version: &str, env: &dyn Fn(&Path) -> Option<(String, PathBuf)>) -> Probe {
    let home = Home::from_fixture("eden-native");
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir_all(dir.path().join("emulators")).expect("mkdir");
    fs::write(dir.path().join("emulators/eden.toml"), toml).expect("write");
    let registry = AdapterRegistry::on(Host {
        path: vec![home.path().join("usr/bin")],
        env: env(home.path())
            .map(|(name, path)| (name, path.into_os_string()))
            .into_iter()
            .collect(),
        ..Host::at(home.path())
    });
    let loaded = intent::load(dir.path(), &registry).expect("the intent loads");
    let adapter = registry
        .adapter("eden", &loaded.targets()["eden"])
        .expect("an adapter");
    let build = home.path().join("candidate");
    fs::create_dir_all(build.join("bin")).expect("mkdir");
    fs::write(build.join("bin/eden"), b"\x7fELF").expect("write");
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(build.join("bin/eden"), fs::Permissions::from_mode(0o755))
            .expect("chmod");
    }
    fs::create_dir_all(build.join("share/metainfo")).expect("mkdir");
    fs::write(
        build.join("share/metainfo/dev.eden_emu.eden.metainfo.xml"),
        format!("<component><releases><release version=\"{version}\" date=\"2026-12-01\"/></releases></component>"),
    )
    .expect("write");
    Probe {
        home,
        build,
        scratch: tempfile::tempdir().expect("temp dir"),
        _intent: dir,
        intent: loaded,
        adapter,
    }
}

fn with_keys(probe: &Probe) {
    let keys = probe.home.path().join(".local/share/eden/keys");
    fs::create_dir_all(&keys).expect("mkdir");
    fs::write(keys.join("prod.keys"), "key = value\n").expect("write");
}

fn run(probe: &Probe, machine: &std::rc::Rc<Machine>) -> update::Report {
    run_tagged(probe, machine, None)
}

fn run_tagged(
    probe: &Probe,
    machine: &std::rc::Rc<Machine>,
    release_tag: Option<&str>,
) -> update::Report {
    run_with(probe, machine, release_tag, &|_| None)
}

fn run_with(
    probe: &Probe,
    machine: &std::rc::Rc<Machine>,
    release_tag: Option<&str>,
    env: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> update::Report {
    let ports = probe::Ports(machine.clone());
    let flatpak = || Ok(());
    update::check(
        &probe.intent,
        probe.adapter.as_ref(),
        &update::Request {
            target: "eden",
            candidate: &update::Candidate {
                tag: release_tag.map(str::to_owned),
                ..update::Candidate::local(&probe.build)
            },
            timeout: Duration::from_secs(60),
            home: probe.home.path(),
            env,
            scratch: probe.scratch.path(),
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

/// What a build does to the scratch config it is given: its path is under XDG_CONFIG_HOME, or
/// `.config` in its home when that is not set, as Eden works it out.
fn edits(change: fn(String) -> String) -> impl Fn(&BTreeMap<String, String>) {
    move |vars| {
        let config = vars
            .get("XDG_CONFIG_HOME")
            .map_or_else(|| Path::new(&vars["HOME"]).join(".config"), PathBuf::from)
            .join("eden/qt-config.ini");
        let text = fs::read_to_string(&config).expect("the scratch config is there");
        fs::write(&config, change(text)).expect("write");
    }
}

const WANTS: &str = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"3x\"\n";

#[test]
fn a_build_that_saves_what_it_was_given_is_intact_and_the_real_home_is_byte_identical() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    let before = support::doctor::snapshot(probe.home.path());
    let machine = Machine::new(edits(|text| format!("{text}\n[Added]\nnew_key=1\n")));

    let report = run(&probe, &machine);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    assert_eq!(report.exit_code(), 0);
    assert_eq!(
        report.added.len(),
        1,
        "an added key is listed for information"
    );
    assert_eq!(support::doctor::snapshot(probe.home.path()), before);
}

#[test]
fn an_emulator_with_no_entries_is_intact_without_starting_the_build() {
    let probe = probe("", "v0.3.0");
    with_keys(&probe);
    let machine = Machine::new(|_| {});

    let report = run(&probe, &machine);

    assert_eq!(report.exit_code(), 0, "{}", report.text());
    assert!(machine.launches.borrow().is_empty(), "no build is started");
    assert!(
        report.text().contains("nothing an update could lose"),
        "{}",
        report.text()
    );
}

#[test]
fn a_file_the_build_did_not_save_is_named_and_its_entries_judged_as_given() {
    let probe = probe(
        &format!("{WANTS}[game.0100000000010000.\"custom.ini\".System]\nuse_docked_mode = 0\n"),
        "v0.3.0",
    );
    with_keys(&probe);
    // The global file is saved (a line added), the game's is not touched.
    let machine = Machine::new(edits(|text| format!("{text}\n")));

    let report = run(&probe, &machine);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    let unsaved: Vec<&String> = report
        .notes
        .iter()
        .filter(|note| note.contains("was not saved by the build"))
        .collect();
    assert_eq!(unsaved.len(), 1, "{:?}", report.notes);
    assert!(
        unsaved[0].contains("custom.ini of game 0100000000010000"),
        "{}",
        unsaved[0]
    );
}

#[test]
fn a_build_that_resets_a_value_is_affected_naming_the_entry() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    let machine = Machine::new(edits(|text| {
        text.replace("resolution_setup=7", "resolution_setup=6")
    }));

    let report = run(&probe, &machine);

    assert_eq!(report.verdict, Verdict::Affected, "{}", report.text());
    assert!(
        matches!(report.entries[0].class, Class::Reset { .. }),
        "{report:?}"
    );
    assert_eq!(report.exit_code(), 1);
}

#[test]
fn eden_without_keys_is_inconclusive_and_the_build_is_never_started() {
    let probe = probe(WANTS, "v0.3.0");
    let machine = Machine::new(|_| {});

    let report = run(&probe, &machine);

    assert!(
        matches!(&report.verdict, Verdict::Inconclusive(why) if why.contains("keys")),
        "{report:?}"
    );
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn a_build_that_writes_the_real_config_is_undone_from_its_bytes_and_inconclusive() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    let real = probe.home.path().join(CONFIG);
    let before = fs::read(&real).expect("read");
    let target = real.clone();
    let machine = Machine::new(move |_| fs::write(&target, "clobbered").expect("write"));

    let report = run(&probe, &machine);

    assert!(
        matches!(&report.verdict, Verdict::Inconclusive(why) if why.contains("restored")),
        "{report:?}"
    );
    assert_eq!(fs::read(&real).expect("read"), before);
}

#[test]
fn a_build_older_than_the_installed_one_is_refused_as_a_downgrade() {
    let probe = probe(WANTS, "v0.0.1");
    with_keys(&probe);
    let machine = Machine::new(|_| {});

    let report = run(&probe, &machine);

    assert!(
        matches!(&report.verdict, Verdict::Refused(why) if why.contains("downgrade")),
        "{report:?}"
    );
    assert_eq!(report.exit_code(), 3);
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn the_build_is_given_a_home_and_xdg_folders_inside_the_scratch_and_none_of_the_users() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    let machine = Machine::new(|_| {});

    let _ = run(&probe, &machine);

    let launch = machine.launches.borrow()[0].clone();
    let vars = probe::variables(&launch);
    assert!(vars["HOME"].starts_with(probe.scratch.path().to_str().expect("utf-8")));
    // The user set none, so the build works them out under the scratch's home, as the install
    // does under the user's: one set where the user has none can move the config elsewhere.
    for name in [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        assert!(!vars.contains_key(name), "{name} is {:?}", vars.get(name));
        assert!(launch.unset.iter().any(|unset| unset == name), "{name}");
    }
}

#[test]
fn an_xdg_folder_the_user_set_is_given_to_the_build_inside_the_scratch() {
    let elsewhere = |home: &Path| Some(("XDG_CONFIG_HOME".to_owned(), home.join("elsewhere")));
    let probe = probe_in(WANTS, "v0.3.0", &elsewhere);
    with_keys(&probe);
    let config = probe.home.path().join("elsewhere");
    fs::create_dir_all(config.join("eden")).expect("mkdir");
    fs::rename(
        probe.home.path().join(".config/eden/qt-config.ini"),
        config.join("eden/qt-config.ini"),
    )
    .expect("move the config");
    let machine = Machine::new(edits(|text| text));
    let env = |name: &str| (name == "XDG_CONFIG_HOME").then(|| config.clone().into_os_string());

    let report = run_with(&probe, &machine, None, &env);

    let launch = machine.launches.borrow()[0].clone();
    let vars = probe::variables(&launch);
    let scratch = probe.scratch.path().to_str().expect("utf-8");
    assert!(vars["XDG_CONFIG_HOME"].starts_with(scratch), "{vars:?}");
    assert!(vars["XDG_CONFIG_HOME"].ends_with("/elsewhere"), "{vars:?}");
    assert!(launch.unset.iter().any(|name| name == "XDG_DATA_HOME"));
    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
}

fn without_a_version(probe: &Probe) {
    fs::remove_file(
        probe
            .build
            .join("share/metainfo/dev.eden_emu.eden.metainfo.xml"),
    )
    .expect("remove");
}

#[test]
fn a_build_whose_version_cannot_be_read_is_inconclusive_without_a_release_tag() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    without_a_version(&probe);
    let machine = Machine::new(|_| {});

    let report = run(&probe, &machine);

    assert!(
        matches!(&report.verdict, Verdict::Inconclusive(why) if why.contains("version")),
        "{report:?}"
    );
    assert!(machine.launches.borrow().is_empty());
}

#[test]
fn the_release_tag_a_candidate_came_from_is_its_version_when_the_build_cannot_say() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    without_a_version(&probe);
    let machine = Machine::new(edits(|text| {
        text.replace("resolution_setup=7", "resolution_setup=6")
    }));

    let report = run_tagged(&probe, &machine, Some("v0.3.0"));

    assert_eq!(report.verdict, Verdict::Affected, "{}", report.text());
    assert_eq!(report.builds.candidate.as_deref(), Some("0.3.0"));
}

#[test]
fn the_downgrade_guard_applies_to_a_version_that_came_from_the_release_tag() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    without_a_version(&probe);
    let machine = Machine::new(|_| {});

    let report = run_tagged(&probe, &machine, Some("v0.0.1"));

    assert_eq!(report.exit_code(), 3, "{}", report.text());
}

#[test]
fn edens_keys_are_linked_file_by_file_and_what_the_build_generates_stays_in_the_scratch() {
    let probe = probe(WANTS, "v0.3.0");
    with_keys(&probe);
    let real = probe.home.path().join(".local/share/eden/keys");
    fs::write(real.join("title.keys_autogenerated"), "old\n").expect("write");
    let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
    let record = seen.clone();
    let save = edits(|text| text);
    let machine = Machine::new(move |vars| {
        let keys = vars
            .get("XDG_DATA_HOME")
            .map_or_else(
                || Path::new(&vars["HOME"]).join(".local/share"),
                PathBuf::from,
            )
            .join("eden/keys");
        *record.borrow_mut() = Some((
            fs::symlink_metadata(&keys).map(|meta| meta.is_dir()).ok(),
            fs::read_link(keys.join("prod.keys")).ok(),
            keys.join("title.keys_autogenerated").exists(),
        ));
        // Eden writes the title keys it works out on every start, and the build may write more.
        fs::write(keys.join("title.keys_autogenerated"), "new").expect("write");
        fs::write(keys.join("leaked.keys"), "new").expect("write");
        save(vars);
    });

    let report = run(&probe, &machine);

    assert_eq!(
        seen.borrow().clone(),
        Some((Some(true), Some(real.join("prod.keys")), false)),
        "a folder of the scratch's, linking the user's keys but not what Eden generates"
    );
    assert_eq!(
        fs::read_to_string(real.join("title.keys_autogenerated")).expect("read"),
        "old\n"
    );
    assert!(!real.join("leaked.keys").exists());
    assert_eq!(
        fs::read_to_string(real.join("prod.keys")).expect("read"),
        "key = value\n"
    );
    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
}
