use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use emukeep_core::adapters::{
    AdapterRegistry, CloseMethod, ProbeRecipe, StartCommand, StartMode, WriteMoment,
};
use emukeep_core::apply::{FIRST_RUN_CAP, Start};
use emukeep_core::intent;
use emukeep_core::update::{
    Clock, Display, Exit, Launch, Launcher, Ports, Running, Watch, Watcher,
};

use super::{launch, make};

fn recipe(start: StartMode) -> ProbeRecipe {
    ProbeRecipe::new(start, CloseMethod::Sigterm, Vec::new())
}

#[test]
fn a_program_is_started_with_its_arguments_on_the_real_home_off_the_desktop() {
    let command = StartCommand::Program {
        program: "/apps/demo".into(),
        args: vec!["--own".to_owned()],
    };
    let recipe = recipe(StartMode::NestedDisplay).with_args(["--recipe"]);

    let launch = launch::of(&command, &recipe, Path::new("/path/to/home"));

    assert_eq!(launch.program, PathBuf::from("/usr/bin/env"));
    assert_eq!(
        launch.args,
        [
            "WAYLAND_DISPLAY=emukeep-no-wayland",
            "/apps/demo",
            "--own",
            "--recipe"
        ],
        "a variable only unset leads libwayland to wayland-0, the session's own"
    );
    assert_eq!(launch.dir, PathBuf::from("/path/to/home"));
    assert_eq!(launch.display, Display::Nested);
    assert!(launch.unset.contains(&"WAYLAND_DISPLAY".to_owned()));
    assert!(
        launch
            .env
            .contains(&("QT_QPA_PLATFORM".into(), "xcb".into()))
    );
    assert!(launch.env.contains(&("GDK_BACKEND".into(), "x11".into())));
    assert!(
        !launch
            .env
            .iter()
            .any(|(name, _)| name == "HOME" || name.starts_with("XDG_")),
        "no redirect: {:?}",
        launch.env
    );
}

#[test]
fn a_flatpak_is_given_no_wayland_socket_and_no_app_path() {
    let command = StartCommand::Flatpak {
        app_id: "org.demo.Demo".to_owned(),
        deployment: None,
    };
    let recipe = recipe(StartMode::NestedDisplay)
        .with_args(["--recipe"])
        .with_env("A", "1");

    let launch = launch::of(&command, &recipe, Path::new("/path/to/home"));

    assert_eq!(
        launch.args,
        [
            "run",
            "--nosocket=wayland",
            "--socket=x11",
            "--env=A=1",
            "--env=QT_QPA_PLATFORM=xcb",
            "--env=GDK_BACKEND=x11",
            "org.demo.Demo",
            "--recipe"
        ]
    );
    assert_eq!(launch.flatpak_app.as_deref(), Some("org.demo.Demo"));
}

/// Time as a number, a build that never ends on its own, and files written at set times or when it
/// closes.
#[derive(Default)]
struct World {
    now: Cell<Duration>,
    writes: Vec<(PathBuf, Duration)>,
    writes_on_close: Vec<PathBuf>,
    window: bool,
    killed: RefCell<Option<Duration>>,
    exited: Cell<bool>,
}

struct Machine(Rc<World>);

impl Clock for Machine {
    fn elapsed(&self) -> Duration {
        self.0.now.get()
    }

    fn sleep(&self, time: Duration) {
        self.0.now.set(self.0.now.get() + time);
        assert!(self.0.now.get() < Duration::from_secs(600), "no cap");
    }
}

impl Launcher for Machine {
    fn launch(&self, _: &Launch) -> Result<Box<dyn Running>, String> {
        Ok(Box::new(Machine(self.0.clone())))
    }

    fn sandbox_env(&self, _: &Launch, _: &[&str]) -> Result<Vec<Option<String>>, String> {
        unreachable!("a first run has no redirect to prove")
    }
}

impl Running for Machine {
    fn exit(&mut self) -> Option<Exit> {
        self.0.exited.get().then_some(Exit { code: Some(0) })
    }

    fn window_up(&mut self) -> bool {
        self.0.window
    }

    fn close_window(&mut self) -> bool {
        if self.0.window {
            self.0.exited.set(true);
        }
        self.0.window
    }

    fn terminate(&mut self) {
        self.0.exited.set(true);
    }

    fn kill(&mut self) {
        *self.0.killed.borrow_mut() = Some(self.0.now.get());
        self.0.exited.set(true);
    }
}

struct Writes {
    world: Rc<World>,
    files: Vec<PathBuf>,
}

impl Watcher for Machine {
    fn watch(&self, files: &[PathBuf]) -> Result<Box<dyn Watch>, String> {
        Ok(Box::new(Writes {
            world: self.0.clone(),
            files: files.to_vec(),
        }))
    }
}

impl Watch for Writes {
    fn written(&mut self, within: Duration) -> bool {
        if !within.is_zero() {
            Machine(self.world.clone()).sleep(within);
        }
        self.world
            .writes
            .iter()
            .any(|(file, at)| self.files.contains(file) && *at <= self.world.now.get())
            || self.world.exited.get()
                && self.world.killed.borrow().is_none()
                && self
                    .world
                    .writes_on_close
                    .iter()
                    .any(|file| self.files.contains(file))
    }
}

fn run(world: &Rc<World>, written: &[PathBuf]) -> Result<(), String> {
    let recipe = recipe(StartMode::NestedDisplay).writing(WriteMoment::AtStart);
    run_as(&recipe, world, written)
}

/// Runs the recipe the generic file adapter gives a target that declares a `first_run`.
fn run_generic(world: &Rc<World>, written: &[PathBuf]) -> Result<(), String> {
    let home = tempfile::tempdir().expect("temp dir");
    let intent = home.path().join("intent");
    std::fs::create_dir_all(intent.join("emulators")).expect("create emulators/");
    std::fs::write(
        intent.join("emulators/demo.toml"),
        "first_run = { command = [\"/apps/demo\"] }\n\
         [paths]\n\"a.ini\" = { path = \"/c/a.ini\", format = \"ini\" }\n",
    )
    .expect("write the intent");
    let registry = AdapterRegistry::new(home.path());
    let loaded = intent::load(&intent, &registry).expect("the intent loads");
    let adapter = registry
        .adapter("demo", &loaded.targets()["demo"])
        .expect("an adapter");
    let recipe = adapter
        .first_run_recipe(&adapter.installs()[0])
        .expect("a first run");
    run_as(&recipe, world, written)
}

fn run_as(recipe: &ProbeRecipe, world: &Rc<World>, written: &[PathBuf]) -> Result<(), String> {
    let machine = Machine(world.clone());
    let command = StartCommand::program("/apps/demo");
    make(
        &Start {
            target: "demo",
            command: &command,
            recipe,
            written,
        },
        Path::new("/path/to/home"),
        &Ports {
            launcher: &machine,
            watcher: &machine,
            clock: &machine,
            interrupted: &|| false,
        },
        FIRST_RUN_CAP,
    )
}

#[test]
fn it_is_closed_only_once_every_file_is_written() {
    let world = Rc::new(World {
        writes: vec![
            ("/c/a.ini".into(), Duration::from_secs(1)),
            ("/c/b.ini".into(), Duration::from_secs(9)),
        ],
        ..World::default()
    });

    run(&world, &["/c/a.ini".into(), "/c/b.ini".into()]).expect("both written");

    assert!(world.now.get() >= Duration::from_secs(9));
    assert!(world.killed.borrow().is_none());
}

#[test]
fn one_that_never_writes_every_file_is_killed_at_the_cap_of_at_most_a_minute() {
    let world = Rc::new(World {
        writes: vec![("/c/a.ini".into(), Duration::from_secs(1))],
        ..World::default()
    });

    let why = run(&world, &["/c/a.ini".into(), "/c/b.ini".into()]).expect_err("capped");

    assert_eq!(
        why,
        "the first run timed out after 60 s and the emulator was killed"
    );
    assert!(FIRST_RUN_CAP <= Duration::from_secs(60));
    assert_eq!(*world.killed.borrow(), Some(FIRST_RUN_CAP));
}

#[test]
fn a_generic_target_that_writes_only_when_it_closes_is_closed_and_judged_afterwards() {
    for window in [true, false] {
        let world = Rc::new(World {
            writes_on_close: vec!["/c/a.ini".into(), "/c/b.ini".into()],
            window,
            ..World::default()
        });

        run_generic(&world, &["/c/a.ini".into(), "/c/b.ini".into()]).expect("written at the close");

        assert!(world.killed.borrow().is_none(), "window: {window}");
        assert!(world.now.get() < FIRST_RUN_CAP, "window: {window}");
    }
}

#[test]
fn a_generic_target_that_writes_at_its_start_is_closed_at_the_write() {
    let world = Rc::new(World {
        writes: vec![("/c/a.ini".into(), Duration::from_secs(1))],
        window: true,
        ..World::default()
    });

    run_generic(&world, &["/c/a.ini".into()]).expect("written at its start");

    assert!(
        world.now.get() < Duration::from_secs(5),
        "it waited {:?}",
        world.now.get()
    );
}

#[test]
fn a_generic_target_that_closed_without_writing_every_file_is_refused() {
    let world = Rc::new(World {
        writes: vec![("/c/a.ini".into(), Duration::from_secs(1))],
        window: true,
        ..World::default()
    });

    let why = run_generic(&world, &["/c/a.ini".into(), "/c/b.ini".into()]).expect_err("refused");

    assert_eq!(why, "the emulator was closed without writing its config");
}

#[test]
fn a_stop_the_command_caught_counts_only_once_it_reaches_a_first_run() {
    use emukeep_core::apply::FirstRun as _;
    let stopped = || true;
    let runner = super::Runner::catching(Path::new("/path/to/home"), &stopped);

    assert!(!runner.interrupted(), "no first run has gone");

    let during = Cell::new(false);
    runner
        .guarded(&mut || {
            during.set(runner.interrupted());
            Ok(())
        })
        .expect("guarded");

    assert!(during.get());
    assert!(runner.interrupted(), "it stays stopped");
}

/// A Flatpak listing that names the app for its first `stale` readings.
struct Listing {
    stale: usize,
    read: Cell<usize>,
}

impl emukeep_core::adapters::ProcessList for Listing {
    fn process_names(&self) -> std::io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
        self.read.set(self.read.get() + 1);
        Ok(if self.read.get() <= self.stale {
            vec!["org.demo.Demo".to_owned()]
        } else {
            vec!["org.other.App".to_owned()]
        })
    }
}

#[test]
fn a_flatpak_still_listed_after_it_closed_is_waited_for() {
    let clock = Machine(Rc::new(World::default()));
    let listing = Listing {
        stale: 7,
        read: Cell::new(0),
    };

    super::gone("org.demo.Demo", &listing, &clock, &|| false).expect("it left the list");

    assert_eq!(listing.read.get(), 8);
}

#[test]
fn a_flatpak_that_stays_listed_fails_the_run_as_it_may_still_save() {
    let clock = Machine(Rc::new(World::default()));
    let listing = Listing {
        stale: usize::MAX,
        read: Cell::new(0),
    };

    let why = super::gone("org.demo.Demo", &listing, &clock, &|| false).expect_err("still there");

    assert_eq!(
        why,
        "the emulator was still running 5 s after it was closed"
    );
}
