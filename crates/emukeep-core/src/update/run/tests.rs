use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use super::*;
use crate::adapters::{CloseMethod, ProbeRecipe, StartMode, WriteMoment};
use crate::update::ports::{Clock, Display, Exit, Launch, Launcher, Running, Watch, Watcher};

const SECOND: Duration = Duration::from_secs(1);

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// A machine whose time is a number: a sleep moves it, and the build is a script of what happens
/// when. Every call is kept, so a test says what was done and in which order.
#[derive(Default)]
struct World {
    now: Cell<Duration>,
    /// Sleeps taken, so a loop with no cap fails the test instead of hanging it.
    sleeps: Cell<u32>,
    calls: RefCell<Vec<String>>,
    /// When the window is up, the build writes its config, and the build ends on its own.
    window_at: Option<Duration>,
    write_at: Option<Duration>,
    exits_at: Option<Duration>,
    /// Whether SIGTERM, or the close request, ends it.
    stubborn: bool,
    ends_on_close_request: bool,
    /// The build has no window to close.
    no_window: bool,
    /// A close request sent sooner than this after the window came up is lost, as Azahar loses
    /// one sent the moment its window maps.
    close_lost_within: Option<Duration>,
    /// The write seen already, so one write is reported once.
    reported: Cell<bool>,
    term_ends_at: Cell<Option<Duration>>,
    /// When the user stops emukeep.
    interrupt_at: Option<Duration>,
}

impl World {
    fn called(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn note(&self, call: &str) {
        self.calls.borrow_mut().push(call.to_owned());
    }
}

struct Machine(Rc<World>);

impl Clock for Machine {
    fn elapsed(&self) -> Duration {
        self.0.now.get()
    }

    fn sleep(&self, time: Duration) {
        self.0.sleeps.set(self.0.sleeps.get() + 1);
        assert!(self.0.sleeps.get() < 10_000, "a wait with no cap");
        self.0.now.set(self.0.now.get() + time);
    }
}

impl Launcher for Machine {
    fn launch(&self, _: &Launch) -> Result<Box<dyn Running>, String> {
        self.0.note("start");
        Ok(Box::new(Build(self.0.clone())))
    }

    fn sandbox_env(&self, _: &Launch, _: &[&str]) -> Result<Vec<Option<String>>, String> {
        unreachable!("the engine does not ask the sandbox")
    }
}

impl Watcher for Machine {
    fn watch(&self, _: &[PathBuf]) -> Result<Box<dyn Watch>, String> {
        self.0.note("watch");
        Ok(Box::new(Writes(self.0.clone())))
    }
}

struct Writes(Rc<World>);

impl Watch for Writes {
    fn written(&mut self, within: Duration) -> bool {
        let world = &self.0;
        let written = |world: &World| {
            world
                .write_at
                .is_some_and(|at| at <= world.now.get() && !world.reported.get())
        };
        if !written(world) && !within.is_zero() {
            Machine(world.clone()).sleep(within);
        }
        if written(world) {
            world.reported.set(true);
            return true;
        }
        false
    }
}

struct Build(Rc<World>);

impl Running for Build {
    fn exit(&mut self) -> Option<Exit> {
        let world = &self.0;
        let at = [world.exits_at, world.term_ends_at.get()]
            .into_iter()
            .flatten()
            .min()?;
        (at <= world.now.get()).then_some(Exit { code: Some(0) })
    }

    fn window_up(&mut self) -> bool {
        !self.0.no_window && self.0.window_at.is_some_and(|at| at <= self.0.now.get())
    }

    fn close_window(&mut self) -> bool {
        self.0.note("close window");
        if !self.window_up() {
            return false;
        }
        let up_at = self.0.window_at.unwrap_or_default();
        if self
            .0
            .close_lost_within
            .is_some_and(|within| self.0.now.get() < up_at + within)
        {
            return true;
        }
        if self.0.ends_on_close_request {
            self.0.term_ends_at.set(Some(self.0.now.get() + SECOND));
        }
        true
    }

    fn terminate(&mut self) {
        self.0.note("terminate");
        if !self.0.stubborn {
            self.0.term_ends_at.set(Some(self.0.now.get() + SECOND));
        }
    }

    fn kill(&mut self) {
        self.0.note("kill");
        self.0.term_ends_at.set(Some(self.0.now.get()));
    }
}

fn launch(display: Display) -> Launch {
    Launch {
        program: "/builds/eden.AppImage".into(),
        args: Vec::new(),
        env: Vec::new(),
        unset: Vec::new(),
        dir: "/scratch/home".into(),
        display,
        flatpak_app: None,
    }
}

fn recipe(start: StartMode, close: CloseMethod, writes: WriteMoment) -> ProbeRecipe {
    ProbeRecipe::new(start, close, Vec::new()).writing(writes)
}

fn run(world: &Rc<World>, recipe: &ProbeRecipe, timeout: Duration) -> Result<Ran, String> {
    let machine = Machine(world.clone());
    execute(
        &launch(match recipe.start {
            StartMode::NestedDisplay => Display::Nested,
            _ => Display::None,
        }),
        recipe,
        &[PathBuf::from("/scratch/home/.config")],
        &Ports {
            launcher: &machine,
            watcher: &machine,
            clock: &machine,
            interrupted: &|| world.interrupt_at.is_some_and(|at| at <= world.now.get()),
        },
        timeout,
    )
}

#[test]
fn a_build_that_writes_on_close_is_closed_only_after_its_window_has_had_time_to_load_the_config() {
    let world = Rc::new(World {
        window_at: Some(secs(4)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            WriteMoment::OnClose,
        ),
        secs(120),
    )
    .expect("ran");

    assert_eq!(world.called(), ["watch", "start", "terminate"]);
    assert!(
        world.now.get() >= secs(4) + AFTER_WINDOW,
        "{:?}",
        world.now.get()
    );
    assert!(
        !ran.wrote,
        "nothing wrote before the close of a build that saves on it"
    );
}

#[test]
fn a_build_that_writes_at_start_is_closed_as_soon_as_the_write_is_seen_not_after_a_settle() {
    let world = Rc::new(World {
        window_at: Some(secs(1)),
        write_at: Some(secs(3)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStart,
        ),
        secs(120),
    )
    .expect("ran");

    assert!(ran.wrote);
    assert_eq!(world.called(), ["watch", "start", "terminate"]);
    assert!(
        world.now.get() < secs(3) + AFTER_WINDOW + secs(2),
        "{:?}",
        world.now.get()
    );
}

#[test]
fn a_build_that_never_writes_at_start_is_killed_at_the_timeout_and_the_probe_is_inconclusive() {
    let world = Rc::new(World {
        window_at: Some(secs(1)),
        ..World::default()
    });

    let why = run(
        &world,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStart,
        ),
        secs(60),
    )
    .expect_err("inconclusive");

    assert!(why.contains("60 s") && why.contains("killed"), "{why}");
    assert_eq!(world.called().last().map(String::as_str), Some("kill"));
    assert!(
        world.now.get() <= secs(60) + secs(1),
        "the cap holds: {:?}",
        world.now.get()
    );
}

#[test]
fn a_build_that_may_migrate_and_found_nothing_to_is_closed_when_the_wait_for_a_write_ends() {
    let world = Rc::new(World {
        window_at: Some(secs(1)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStartWhenMigrating,
        ),
        secs(120),
    )
    .expect("ran");

    assert!(!ran.wrote);
    assert_eq!(world.called(), ["watch", "start", "terminate"]);
    assert!(world.now.get() >= MIGRATION_WAIT);
}

#[test]
fn a_build_that_may_migrate_has_the_whole_wait_from_its_own_start() {
    let world = Rc::new(World {
        now: Cell::new(secs(18)),
        write_at: Some(secs(25)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStartWhenMigrating,
        ),
        secs(120),
    )
    .expect("ran");

    assert!(
        ran.wrote,
        "the probe's own setup took no time from the build"
    );
}

#[test]
fn an_interrupted_probe_kills_the_build_and_says_so() {
    let world = Rc::new(World {
        interrupt_at: Some(secs(3)),
        ..World::default()
    });

    let why = run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStart,
        ),
        secs(120),
    )
    .expect_err("interrupted");

    assert!(why.contains("interrupted"), "{why}");
    assert_eq!(world.called(), ["watch", "start", "kill"]);
}

#[test]
fn a_build_that_may_migrate_and_does_is_closed_at_the_write() {
    let world = Rc::new(World {
        write_at: Some(secs(2)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStartWhenMigrating,
        ),
        secs(120),
    )
    .expect("ran");

    assert!(ran.wrote);
    assert!(world.now.get() < MIGRATION_WAIT);
}

#[test]
fn a_build_that_exits_before_writing_is_inconclusive_with_its_exit_code() {
    let world = Rc::new(World {
        exits_at: Some(secs(2)),
        ..World::default()
    });

    let why = run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::AtStart,
        ),
        secs(120),
    )
    .expect_err("inconclusive");

    assert!(why.contains("exited") && why.contains("code 0"), "{why}");
    assert!(why.contains("before"), "{why}");
}

#[test]
fn a_build_that_wrote_and_exited_by_itself_has_written() {
    let world = Rc::new(World {
        write_at: Some(secs(2)),
        exits_at: Some(secs(2)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::OnClose,
        ),
        secs(120),
    )
    .expect("ran");

    assert!(ran.wrote);
    assert!(!world.called().contains(&"terminate".to_owned()));
}

#[test]
fn a_window_close_is_asked_first_and_sigterm_is_only_the_fallback_when_it_goes_unheeded() {
    let world = Rc::new(World {
        window_at: Some(secs(1)),
        ends_on_close_request: true,
        ..World::default()
    });

    run(
        &world,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::WmDeleteWindow,
            WriteMoment::OnClose,
        ),
        secs(120),
    )
    .expect("ran");

    assert_eq!(world.called(), ["watch", "start", "close window"]);

    let ignoring = Rc::new(World {
        window_at: Some(secs(1)),
        ..World::default()
    });
    run(
        &ignoring,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::WmDeleteWindow,
            WriteMoment::OnClose,
        ),
        secs(120),
    )
    .expect("ran");
    assert_eq!(
        ignoring.called(),
        ["watch", "start", "close window", "terminate"],
        "the window ignored the request, so the build was asked as a process"
    );
}

#[test]
fn a_build_that_will_not_close_is_killed_and_the_probe_says_it_did_not_save() {
    let world = Rc::new(World {
        window_at: Some(secs(1)),
        stubborn: true,
        ..World::default()
    });

    let why = run(
        &world,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::Sigterm,
            WriteMoment::OnClose,
        ),
        secs(600),
    )
    .expect_err("inconclusive");

    assert!(
        why.contains("did not close") && why.contains("killed"),
        "{why}"
    );
    assert_eq!(world.called().last().map(String::as_str), Some("kill"));
}

#[test]
fn a_build_with_no_window_is_given_the_settle_time_before_it_is_closed() {
    let world = Rc::new(World::default());

    run(
        &world,
        &recipe(
            StartMode::NoDisplay,
            CloseMethod::Sigterm,
            WriteMoment::OnClose,
        ),
        secs(120),
    )
    .expect("ran");

    assert!(world.now.get() >= SETTLE, "{:?}", world.now.get());
}

#[test]
fn a_build_that_writes_at_start_has_its_window_left_to_settle_before_it_is_asked_to_close() {
    // Azahar writes its config before its window maps, loses a close request sent the moment it
    // does, and ignores SIGTERM: closed at once, it is killed and saves nothing.
    let world = Rc::new(World {
        write_at: Some(secs(1)),
        window_at: Some(secs(1)),
        ends_on_close_request: true,
        stubborn: true,
        close_lost_within: Some(Duration::from_millis(200)),
        ..World::default()
    });

    let ran = run(
        &world,
        &recipe(
            StartMode::NestedDisplay,
            CloseMethod::WmDeleteWindow,
            WriteMoment::AtStart,
        ),
        secs(120),
    )
    .expect("closed by its window");

    assert!(ran.wrote);
    assert_eq!(world.called(), ["watch", "start", "close window"]);
}

#[test]
fn a_run_that_is_not_a_probe_names_itself_and_what_it_started_in_what_it_says() {
    let said = |world: World| {
        let world = Rc::new(world);
        let machine = Machine(world.clone());
        execute_as(
            &Wording {
                run: "the first run",
                build: "the emulator",
            },
            &launch(Display::None),
            &recipe(
                StartMode::NoDisplay,
                CloseMethod::Sigterm,
                WriteMoment::AtStart,
            ),
            &[PathBuf::from("/scratch/home/.config")],
            &Ports {
                launcher: &machine,
                watcher: &machine,
                clock: &machine,
                interrupted: &|| world.interrupt_at.is_some_and(|at| at <= world.now.get()),
            },
            secs(60),
        )
        .expect_err("no write")
    };

    let capped = said(World::default());
    assert_eq!(
        capped,
        "the first run timed out after 60 s and the emulator was killed"
    );
    let ended = said(World {
        exits_at: Some(secs(2)),
        ..World::default()
    });
    assert_eq!(
        ended,
        "the emulator exited (code 0) before its config was written"
    );
    let interrupted = said(World {
        interrupt_at: Some(secs(1)),
        ..World::default()
    });
    assert_eq!(
        interrupted,
        "the first run was interrupted and the emulator was killed"
    );
}
