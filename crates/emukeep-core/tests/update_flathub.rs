//! A candidate of a Flatpak install is a Flathub commit of its installed ref: pulled without
//! deploying, checked out whole into the cache, and deleted when the probe is done. The Flatpak
//! port is a fake, and nothing here reaches Flathub.

mod support;

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host};
use emukeep_core::intent;
use emukeep_core::update::{
    self, Candidate, Fetcher, Flathub, Http, Obtained, Reply, Report, Verdict,
};
use support::flatpak::FakeFlatpak;
use support::homes::Home;
use support::probe::{self, Machine};

const APP: &str = "org.DolphinEmu.dolphin-emu";
const INSTALLED: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";
const TIP: &str = "27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67";
const OLDER: &str = "3aa5af06d81c26e5733bbbc9c37007f6c6284643a1c380add6eb1da19ec8fefa";
const INTENT: &str = "[\"GFX.ini\".Settings]\nShowFPS = true\n";

/// A network that fails the test when it is asked: a Flathub candidate is not fetched over HTTP.
struct NoHttp;

impl Http for NoHttp {
    fn get(&self, url: &str, _: &[(String, String)]) -> Result<Reply, String> {
        panic!("asked the network for {url}");
    }

    fn download(&self, url: &str, _: &Path, _: u64) -> Result<(), String> {
        panic!("downloaded {url}");
    }
}

struct Setup {
    home: Home,
    cache: tempfile::TempDir,
    adapter: Box<dyn Adapter>,
    intent: intent::Intent,
    _intent_dir: tempfile::TempDir,
}

/// What a test varies about the installed app and the intent.
struct World {
    emulator: &'static str,
    fixture: &'static str,
    app: &'static str,
    toml: &'static str,
    /// The text of `emukeep.toml`.
    shared: String,
    branch: &'static str,
    /// Whether the app is in the system installation.
    system: bool,
}

impl World {
    fn dolphin() -> Self {
        Self {
            emulator: "dolphin",
            fixture: "dolphin-flatpak",
            app: APP,
            toml: INTENT,
            shared: String::new(),
            branch: "stable",
            system: false,
        }
    }

    fn setup(self) -> Setup {
        let home = Home::from_fixture(self.fixture);
        home.deploy_flatpak(
            self.app,
            self.branch,
            INSTALLED,
            &format!(
                "[Application]\nname={}\nruntime=org.kde.Platform/x86_64/6.11\ncommand=run\n",
                self.app
            ),
        );
        let system_root = home.path().join("var/lib/flatpak");
        if self.system {
            let user = home.path().join(".local/share/flatpak/app").join(self.app);
            fs::create_dir_all(system_root.join("app")).expect("mkdir");
            fs::rename(user, system_root.join("app").join(self.app)).expect("move");
        }
        let intent_dir = tempfile::tempdir().expect("temp dir");
        fs::create_dir_all(intent_dir.path().join("emulators")).expect("mkdir");
        fs::write(
            intent_dir
                .path()
                .join(format!("emulators/{}.toml", self.emulator)),
            self.toml,
        )
        .expect("write");
        fs::write(intent_dir.path().join("emukeep.toml"), &self.shared).expect("write");
        let registry = AdapterRegistry::on(Host {
            flatpak_system: self.system.then_some(system_root),
            ..Host::at(home.path())
        });
        let intent = intent::load(intent_dir.path(), &registry).expect("the intent loads");
        let adapter = registry
            .adapter(self.emulator, &intent.targets()[self.emulator])
            .expect("an adapter");
        Setup {
            home,
            cache: tempfile::tempdir().expect("temp dir"),
            adapter,
            intent,
            _intent_dir: intent_dir,
        }
    }
}

fn dolphin() -> Setup {
    World::dolphin().setup()
}

fn obtain(
    setup: &Setup,
    emulator: &str,
    flatpak: &FakeFlatpak,
    interrupted: &dyn Fn() -> bool,
) -> Result<Obtained, Box<Report>> {
    let free = |_: &Path| Ok(u64::MAX);
    Candidate::following(
        &setup.intent,
        setup.adapter.as_ref(),
        emulator,
        &Fetcher {
            cache: setup.cache.path(),
            token: None,
            free: &free,
            http: &NoHttp,
        },
        &Flathub {
            cache: setup.cache.path(),
            flatpak,
            interrupted,
        },
    )
}

fn refused(result: Result<Obtained, Box<Report>>) -> String {
    match result {
        Err(report) => match report.verdict {
            Verdict::Refused(why) => why,
            other => panic!("not refused: {other:?}"),
        },
        Ok(_) => panic!("a candidate was obtained"),
    }
}

fn inconclusive(result: Result<Obtained, Box<Report>>) -> String {
    match result {
        Err(report) => match report.verdict {
            Verdict::Inconclusive(why) => why,
            other => panic!("not inconclusive: {other:?}"),
        },
        Ok(_) => panic!("a candidate was obtained"),
    }
}

fn nothing_left(cache: &Path) -> bool {
    walk(cache).is_empty()
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            found.push(entry.path());
            found.extend(walk(&entry.path()));
        }
    }
    found
}

#[test]
fn the_tip_is_pulled_without_deploying_and_checked_out_whole_beside_nothing_else_of_the_install() {
    let setup = dolphin();
    let before = support::doctor::snapshot(setup.home.path());
    let flatpak = FakeFlatpak::default();

    let obtained = obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");

    let candidate = &obtained.candidate;
    assert_eq!(candidate.commit.as_deref(), Some(TIP));
    assert_eq!(candidate.path, setup.cache.path().join("dolphin").join(TIP));
    assert!(candidate.path.join("files").is_dir() && candidate.path.join("metadata").is_file());
    assert!(candidate.source.contains("Flathub"), "{}", candidate.source);
    assert_eq!(
        *flatpak.calls.borrow(),
        [
            format!("remote_info --user app/{APP}/x86_64/stable tip"),
            format!("pull --user app/{APP}/x86_64/stable {TIP}"),
            format!(
                "checkout  {} {TIP}",
                setup
                    .home
                    .path()
                    .join(".local/share/flatpak/repo")
                    .display()
            ),
        ]
    );
    assert_eq!(
        support::doctor::snapshot(setup.home.path()),
        before,
        "the active commit and the deployed build are as they were"
    );
}

#[test]
fn an_install_in_the_system_installation_is_pulled_there() {
    let setup = World {
        system: true,
        ..World::dolphin()
    }
    .setup();
    let flatpak = FakeFlatpak::default();

    obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");

    let system = setup.home.path().join("var/lib/flatpak");
    assert!(flatpak.calls_of("remote_info")[0].starts_with("remote_info --system "));
    assert!(
        flatpak.calls_of("pull")[0].starts_with("pull --system "),
        "{:?}",
        flatpak.calls
    );
    assert!(flatpak.calls_of("checkout")[0].contains(&system.join("repo").display().to_string()));
}

#[test]
fn the_tip_that_is_the_installed_commit_is_refused_and_nothing_is_pulled_checked_out_or_run() {
    let setup = dolphin();
    let flatpak = FakeFlatpak {
        tip: INSTALLED.to_owned(),
        ..FakeFlatpak::default()
    };

    let why = refused(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert_eq!(
        why,
        format!("nothing to probe: {INSTALLED} is the installed commit")
    );
    assert!(flatpak.calls_of("pull").is_empty() && flatpak.calls_of("checkout").is_empty());
    assert!(nothing_left(setup.cache.path()));
}

/// Writes the deployment's `deploy` file as Flatpak does: a GVariant whose first member is the
/// origin, followed by the rest of it.
fn installed_from(setup: &Setup, origin: &str) {
    let deploy = setup
        .home
        .path()
        .join(".local/share/flatpak/app")
        .join(APP)
        .join("x86_64/stable")
        .join(INSTALLED)
        .join("deploy");
    let mut bytes = origin.as_bytes().to_vec();
    bytes.extend_from_slice(b"\0d9d4e09\0\0\0rest of the variant");
    fs::write(deploy, bytes).expect("write the deploy file");
}

#[test]
fn an_app_installed_from_another_remote_is_refused_before_flathub_is_asked() {
    let setup = dolphin();
    installed_from(&setup, "flathub-beta");
    let flatpak = FakeFlatpak::default();

    let why = refused(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert_eq!(
        why,
        "dolphin is installed from the remote \"flathub-beta\", and a Flatpak's candidate is only taken from flathub"
    );
    assert!(flatpak.calls.borrow().is_empty(), "{:?}", flatpak.calls);
}

#[test]
fn an_app_installed_from_flathub_is_followed() {
    let setup = dolphin();
    installed_from(&setup, "flathub");
    let flatpak = FakeFlatpak::default();

    let obtained = obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");

    assert_eq!(obtained.candidate.commit.as_deref(), Some(TIP));
}

#[test]
fn a_tip_that_is_no_commit_id_is_inconclusive_and_leaves_the_cache_alone() {
    let setup = dolphin();
    let kept = setup.cache.path().join("dolphin").join(OLDER);
    fs::create_dir_all(&kept).expect("mkdir");
    let flatpak = FakeFlatpak {
        tip: String::new(),
        ..FakeFlatpak::default()
    };

    let why = inconclusive(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert!(why.contains("no commit id"), "{why}");
    assert!(kept.is_dir(), "the cache of the emulator was emptied");
    assert!(flatpak.calls_of("pull").is_empty());
}

fn pinned(commit: &str) -> World {
    World {
        shared: format!("[update.dolphin]\npin = \"{commit}\"\n"),
        ..World::dolphin()
    }
}

#[test]
fn a_pinned_commit_is_fetched_with_commit_and_the_installed_one_is_refused_too() {
    let flatpak = FakeFlatpak {
        older: vec![OLDER.to_owned(), INSTALLED.to_owned()],
        ..FakeFlatpak::default()
    };

    let setup = pinned(OLDER).setup();
    let obtained = obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");
    let installed = pinned(INSTALLED).setup();
    let why = refused(obtain(&installed, "dolphin", &flatpak, &|| false));

    assert_eq!(obtained.candidate.commit.as_deref(), Some(OLDER));
    assert_eq!(
        flatpak.calls_of("remote_info")[0],
        format!("remote_info --user app/{APP}/x86_64/stable {OLDER}")
    );
    assert_eq!(
        flatpak.calls_of("pull"),
        [format!("pull --user app/{APP}/x86_64/stable {OLDER}")]
    );
    assert!(
        why.contains("nothing to probe") && why.contains(INSTALLED),
        "{why}"
    );
}

#[test]
fn a_pin_that_is_no_commit_id_or_that_flathub_does_not_have_is_refused_before_anything_is_pulled() {
    let flatpak = FakeFlatpak::default();

    let tag = refused(obtain(
        &pinned("v2.5").setup(),
        "dolphin",
        &flatpak,
        &|| false,
    ));
    let unknown = refused(obtain(&pinned(OLDER).setup(), "dolphin", &flatpak, &|| {
        false
    }));
    // OSTree reads lowercase digits only, so an uppercase pin would fail as a lookup.
    let upper = OLDER.to_uppercase();
    let uppercase = refused(obtain(
        &pinned(&upper).setup(),
        "dolphin",
        &flatpak,
        &|| false,
    ));

    assert!(tag.contains("commit id") && tag.contains("v2.5"), "{tag}");
    assert!(
        uppercase.contains("commit id") && uppercase.contains(&upper),
        "{uppercase}"
    );
    assert!(
        unknown.contains(OLDER) && unknown.contains("no commit"),
        "{unknown}"
    );
    assert!(flatpak.calls_of("pull").is_empty());
    assert_eq!(
        flatpak.calls_of("remote_info").len(),
        1,
        "only the unknown pin is looked up"
    );
}

#[test]
fn a_named_channel_that_is_not_the_installed_branch_is_refused_with_the_branches_flathub_has() {
    let setup = World {
        shared: "[update.dolphin]\nchannel = \"beta\"\n".to_owned(),
        ..World::dolphin()
    }
    .setup();
    let flatpak = FakeFlatpak {
        branches: vec!["stable".to_owned(), "beta".to_owned()],
        ..FakeFlatpak::default()
    };

    let why = refused(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert!(why.contains("beta") && why.contains("stable"), "{why}");
    assert!(why.contains("branches Flathub has: stable, beta"), "{why}");
    assert!(flatpak.calls_of("remote_info").is_empty() && flatpak.calls_of("pull").is_empty());
}

#[test]
fn a_channel_that_is_not_named_follows_the_branch_the_app_is_installed_on() {
    let setup = World {
        branch: "beta",
        ..World::dolphin()
    }
    .setup();
    let flatpak = FakeFlatpak::default();

    obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");

    assert_eq!(
        flatpak.calls_of("remote_info"),
        [format!("remote_info --user app/{APP}/x86_64/beta tip")]
    );
}

#[test]
fn a_channel_named_as_the_installed_branch_is_followed() {
    let setup = World {
        shared: "[update.dolphin]\nchannel = \"stable\"\n".to_owned(),
        ..World::dolphin()
    }
    .setup();

    obtain(&setup, "dolphin", &FakeFlatpak::default(), &|| false).expect("a candidate");
}

#[test]
fn ryubings_flatpak_is_refused_before_anything_is_fetched() {
    let setup = World {
        emulator: "ryubing",
        fixture: "ryubing-flatpak",
        app: "io.github.ryubing.Ryujinx",
        toml: "[\"Config.json\"]\nres_scale = 2\n",
        ..World::dolphin()
    }
    .setup();
    let flatpak = FakeFlatpak::default();

    let why = refused(obtain(&setup, "ryubing", &flatpak, &|| false));

    assert!(why.contains("cannot be probed"), "{why}");
    assert!(flatpak.calls.borrow().is_empty(), "{:?}", flatpak.calls);
}

#[test]
fn flathub_that_cannot_be_reached_is_inconclusive_and_pulls_nothing() {
    let setup = dolphin();
    let flatpak = FakeFlatpak::default().failing("remote_info", "Server returned status 503");

    let why = inconclusive(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert!(why.contains("Flathub") && why.contains("503"), "{why}");
    assert!(flatpak.calls_of("pull").is_empty());
    assert!(nothing_left(setup.cache.path()));
}

#[test]
fn a_pull_that_fails_is_inconclusive_and_so_is_a_polkit_refusal_for_a_system_install() {
    let flatpak = FakeFlatpak::default().failing(
        "pull",
        "Flatpak system operation Configure not allowed for user",
    );
    let setup = World {
        system: true,
        ..World::dolphin()
    }
    .setup();

    let why = inconclusive(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert!(why.contains("pull") && why.contains("not allowed"), "{why}");
    assert!(flatpak.calls_of("checkout").is_empty());
    assert!(nothing_left(setup.cache.path()));
}

#[test]
fn a_checkout_that_fails_is_inconclusive_and_leaves_no_folder_behind() {
    let setup = dolphin();
    let flatpak = FakeFlatpak {
        checkout_with: Box::new(|to| {
            fs::create_dir_all(to.join("files")).expect("mkdir");
        }),
        ..FakeFlatpak::default()
    }
    .failing("checkout", "ostree: no space left on device");

    let why = inconclusive(obtain(&setup, "dolphin", &flatpak, &|| false));

    assert!(
        why.contains("checkout") && why.contains("no space"),
        "{why}"
    );
    assert!(nothing_left(setup.cache.path()));
}

#[test]
fn the_checkout_is_deleted_when_the_candidate_is_dropped_and_a_stale_one_is_replaced() {
    let setup = dolphin();
    let stale = setup.cache.path().join("dolphin").join(TIP);
    fs::create_dir_all(stale.join("files")).expect("mkdir");
    fs::write(stale.join("left-by-a-killed-run"), "x").expect("write");

    let obtained =
        obtain(&setup, "dolphin", &FakeFlatpak::default(), &|| false).expect("a candidate");

    assert!(
        !obtained
            .candidate
            .path
            .join("left-by-a-killed-run")
            .exists()
    );
    drop(obtained);
    assert!(
        nothing_left(setup.cache.path()),
        "{:?}",
        walk(setup.cache.path())
    );
}

#[test]
fn an_interruption_after_the_pull_stops_before_the_checkout() {
    let setup = dolphin();
    let flag = Rc::new(Cell::new(false));
    let raised = flag.clone();
    let flatpak = FakeFlatpak {
        after_pull: Box::new(move || raised.set(true)),
        ..FakeFlatpak::default()
    };

    let why = inconclusive(obtain(&setup, "dolphin", &flatpak, &|| flag.get()));

    assert!(why.contains("interrupted"), "{why}");
    assert!(flatpak.calls_of("checkout").is_empty());
    assert!(nothing_left(setup.cache.path()));
}

#[test]
fn eden_dolphin_and_retroarch_installed_as_flatpaks_have_a_flathub_candidate_and_not_use_build() {
    for (emulator, fixture, app, toml) in [
        (
            "eden",
            "eden-flatpak",
            "dev.eden_emu.eden",
            "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n",
        ),
        (
            "retroarch",
            "retroarch-flatpak",
            "org.libretro.RetroArch",
            "[\"retroarch.cfg\"]\nvideo_vsync = \"true\"\n",
        ),
    ] {
        let setup = World {
            emulator,
            fixture,
            app,
            toml,
            ..World::dolphin()
        }
        .setup();
        let flatpak = FakeFlatpak::default();

        let obtained = obtain(&setup, emulator, &flatpak, &|| false)
            .unwrap_or_else(|report| panic!("{emulator}: {}", report.text()));

        assert_eq!(
            obtained.candidate.commit.as_deref(),
            Some(TIP),
            "{emulator}"
        );
        assert_eq!(
            flatpak.calls_of("pull"),
            [format!("pull --user app/{app}/x86_64/stable {TIP}")],
            "{emulator}"
        );
    }
}

#[test]
fn a_program_install_keeps_its_github_release() {
    let setup = World {
        emulator: "cemu",
        fixture: "cemu-appimage",
        app: "info.cemu.Cemu",
        toml: "[\"settings.xml\".content]\ncheck_update = false\n",
        ..World::dolphin()
    };
    // No deployment is made: the fixture has no Flatpak.
    let home = Home::from_fixture(setup.fixture);
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir_all(dir.path().join("emulators")).expect("mkdir");
    fs::write(dir.path().join("emulators/cemu.toml"), setup.toml).expect("write");
    let registry = AdapterRegistry::on(Host {
        flatpak_system: None,
        ..Host::at(home.path())
    });
    let intent = intent::load(dir.path(), &registry).expect("loads");
    let adapter = registry
        .adapter("cemu", &intent.targets()["cemu"])
        .expect("adapter");
    let flatpak = FakeFlatpak::default();
    let cache = tempfile::tempdir().expect("temp dir");
    let free = |_: &Path| Ok(u64::MAX);
    struct Offline;
    impl Http for Offline {
        fn get(&self, url: &str, _: &[(String, String)]) -> Result<Reply, String> {
            Err(format!("asked {url}"))
        }
        fn download(&self, url: &str, _: &Path, _: u64) -> Result<(), String> {
            Err(format!("asked {url}"))
        }
    }

    let result = Candidate::following(
        &intent,
        adapter.as_ref(),
        "cemu",
        &Fetcher {
            cache: cache.path(),
            token: None,
            free: &free,
            http: &Offline,
        },
        &Flathub {
            cache: cache.path(),
            flatpak: &flatpak,
            interrupted: &|| false,
        },
    );

    let why = inconclusive(result);
    assert!(
        why.contains("api.github.com/repos/cemu-project/Cemu"),
        "{why}"
    );
    assert!(flatpak.calls.borrow().is_empty());
}

/// A checkout that is a Flatpak app folder of Dolphin at `version`.
fn app_folder(version: &'static str) -> Box<dyn Fn(&Path)> {
    Box::new(move |to| {
        let metainfo = to.join("files/share/metainfo");
        fs::create_dir_all(&metainfo).expect("mkdir");
        fs::write(
            to.join("metadata"),
            format!("[Application]\nname={APP}\nruntime=org.kde.Platform/x86_64/6.11\ncommand=dolphin-emu-wrapper\n"),
        )
        .expect("write");
        fs::write(
            metainfo.join(format!("{APP}.metainfo.xml")),
            format!("<component><releases><release version=\"{version}\" date=\"2026-12-22\"/></releases></component>"),
        )
        .expect("write");
    })
}

/// Probes what was obtained, then ends it as the command does.
fn probe_obtained(
    setup: &Setup,
    obtained: Obtained,
    machine: &Rc<Machine>,
    flatpak: &FakeFlatpak,
    interrupted: &dyn Fn() -> bool,
) -> Report {
    let ports = probe::Ports(machine.clone());
    let env = |_: &str| None;
    let ok = || Ok(());
    let report = update::check(
        &setup.intent,
        setup.adapter.as_ref(),
        &update::Request {
            target: "dolphin",
            candidate: &obtained.candidate,
            timeout: std::time::Duration::from_secs(60),
            home: setup.home.path(),
            env: &env,
            scratch: Path::new("/unused"),
            flatpak: &ok,
            install_runtimes: true,
            flathub: flatpak,
        },
        &update::Ports {
            launcher: &ports,
            watcher: &ports,
            clock: &ports,
            interrupted,
        },
    );
    obtained.finish(report)
}

#[test]
fn a_new_commit_of_the_same_version_is_probed_and_its_checkout_is_deleted_after() {
    let setup = dolphin();
    let flatpak = FakeFlatpak {
        checkout_with: app_folder("2609b"),
        ..FakeFlatpak::default()
    };
    let obtained = obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");
    let path = obtained.candidate.path.clone();
    let machine = Machine::new(|_| {});

    let report = probe_obtained(&setup, obtained, &machine, &flatpak, &|| false);

    assert_eq!(report.verdict, Verdict::Intact, "{}", report.text());
    let args = machine.launches.borrow()[0].args.join(" ");
    assert!(
        args.contains(&format!("--app-path={}", path.join("files").display())),
        "{args}"
    );
    assert_eq!(report.builds.installed_commit.as_deref(), Some(INSTALLED));
    assert_eq!(report.builds.candidate_commit.as_deref(), Some(TIP));
    assert!(!path.exists());
    assert!(nothing_left(setup.cache.path()));
}

#[test]
fn a_pinned_commit_of_an_older_version_is_refused_as_a_downgrade_and_its_checkout_is_deleted() {
    let setup = pinned(OLDER).setup();
    let flatpak = FakeFlatpak {
        older: vec![OLDER.to_owned()],
        checkout_with: app_folder("2606"),
        ..FakeFlatpak::default()
    };
    let obtained = obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");
    let machine = Machine::new(|_| {});

    let report = probe_obtained(&setup, obtained, &machine, &flatpak, &|| false);

    assert!(
        matches!(&report.verdict, Verdict::Refused(why) if why.contains("downgrade")),
        "{}",
        report.text()
    );
    assert!(machine.launches.borrow().is_empty());
    assert!(nothing_left(setup.cache.path()));
}

#[test]
fn a_probe_stopped_by_ctrl_c_or_sigterm_kills_the_build_and_deletes_the_checkout() {
    let setup = dolphin();
    let flatpak = FakeFlatpak {
        checkout_with: app_folder("2609b"),
        ..FakeFlatpak::default()
    };
    let obtained = obtain(&setup, "dolphin", &flatpak, &|| false).expect("a candidate");
    let path = obtained.candidate.path.clone();
    let machine = Machine::new(|_| {});
    let signalled = Cell::new(false);

    // The signal comes once the build is up.
    let interrupted = || {
        let started = !machine.launches.borrow().is_empty();
        signalled.set(signalled.get() || started);
        signalled.get()
    };
    let report = probe_obtained(&setup, obtained, &machine, &flatpak, &interrupted);

    assert!(
        matches!(&report.verdict, Verdict::Inconclusive(why) if why.contains("interrupted")),
        "{}",
        report.text()
    );
    assert_eq!(machine.closes.borrow().as_slice(), ["kill"]);
    assert!(!path.exists());
    assert!(nothing_left(setup.cache.path()));
}
