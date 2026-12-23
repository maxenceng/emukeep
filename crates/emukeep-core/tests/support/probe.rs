//! A machine for `check-update` tests: a clock that only moves when slept on, and a build that
//! does what the test says to the scratch the probe gave it.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use emukeep_core::update::{Clock, Exit, Launch, Launcher, Running, Watch, Watcher};

/// What the build does when it starts: given the environment it was started with.
pub type Behaviour = Box<dyn Fn(&BTreeMap<String, String>)>;

pub struct Machine {
    now: Cell<Duration>,
    behaviour: Behaviour,
    wrote: Cell<bool>,
    pub launches: RefCell<Vec<Launch>>,
    /// What the sandbox reports for a redirected variable; `None` follows the launch.
    pub sandbox: RefCell<Option<Vec<Option<String>>>>,
    /// How the build was closed, in order: `close window`, `terminate`, `kill`.
    pub closes: RefCell<Vec<&'static str>>,
    /// Whether the build saves a config when it starts.
    saves: bool,
}

impl Machine {
    pub fn new(behaviour: impl Fn(&BTreeMap<String, String>) + 'static) -> Rc<Self> {
        Rc::new(Self {
            now: Cell::new(Duration::ZERO),
            behaviour: Box::new(behaviour),
            wrote: Cell::new(false),
            launches: RefCell::new(Vec::new()),
            sandbox: RefCell::new(None),
            closes: RefCell::new(Vec::new()),
            saves: true,
        })
    }

    /// A build that writes nothing, as one that finds nothing to migrate.
    pub fn silent() -> Rc<Self> {
        Rc::new(Self {
            now: Cell::new(Duration::ZERO),
            behaviour: Box::new(|_| {}),
            wrote: Cell::new(false),
            launches: RefCell::new(Vec::new()),
            sandbox: RefCell::new(None),
            closes: RefCell::new(Vec::new()),
            saves: false,
        })
    }
}

/// The variables a launch sets, whether as the environment or as a Flatpak's `--env=`.
/// The variables a launch gives the build: its own environment, or for a Flatpak the
/// `NAME=value` that `--command=env` is given after the app id, before the app's command.
/// `--env=` is not one: Flatpak sets the XDG folders after it, so those never reach the app.
pub fn variables(launch: &Launch) -> BTreeMap<String, String> {
    let mut vars: BTreeMap<String, String> = launch.env.iter().cloned().collect();
    if let Some(app) = &launch.flatpak_app
        && launch.args.iter().any(|arg| arg == "--command=env")
        && let Some(at) = launch.args.iter().position(|arg| arg == app)
    {
        for arg in &launch.args[at + 1..] {
            let Some((name, value)) = arg.split_once('=') else {
                break;
            };
            vars.insert(name.to_owned(), value.to_owned());
        }
    }
    vars
}

/// The command a Flatpak launch runs behind `env`: the first argument after the app id that is
/// no `NAME=value`.
pub fn flatpak_command(launch: &Launch) -> Option<String> {
    let app = launch.flatpak_app.as_ref()?;
    let at = launch.args.iter().position(|arg| arg == app)?;
    launch.args[at + 1..]
        .iter()
        .find(|arg| !arg.contains('='))
        .cloned()
}

pub struct Ports(pub Rc<Machine>);

impl Clock for Ports {
    fn elapsed(&self) -> Duration {
        self.0.now.get()
    }

    fn sleep(&self, time: Duration) {
        self.0.now.set(self.0.now.get() + time);
    }
}

impl Launcher for Ports {
    fn launch(&self, launch: &Launch) -> Result<Box<dyn Running>, String> {
        self.0.launches.borrow_mut().push(launch.clone());
        (self.0.behaviour)(&variables(launch));
        self.0.wrote.set(self.0.saves);
        Ok(Box::new(Build {
            ended: false,
            machine: self.0.clone(),
        }))
    }

    fn sandbox_env(&self, launch: &Launch, names: &[&str]) -> Result<Vec<Option<String>>, String> {
        if let Some(seen) = self.0.sandbox.borrow().clone() {
            return Ok(seen);
        }
        let vars = variables(launch);
        Ok(names.iter().map(|name| vars.get(*name).cloned()).collect())
    }
}

impl Watcher for Ports {
    fn watch(&self, _: &[PathBuf]) -> Result<Box<dyn Watch>, String> {
        Ok(Box::new(Seen(self.0.clone())))
    }
}

struct Seen(Rc<Machine>);

impl Watch for Seen {
    fn written(&mut self, within: Duration) -> bool {
        if self.0.wrote.get() {
            return true;
        }
        // A wait for a write that does not come is time passing.
        self.0.now.set(self.0.now.get() + within);
        false
    }
}

struct Build {
    ended: bool,
    machine: Rc<Machine>,
}

impl Running for Build {
    fn exit(&mut self) -> Option<Exit> {
        self.ended.then_some(Exit { code: Some(0) })
    }

    fn window_up(&mut self) -> bool {
        true
    }

    fn close_window(&mut self) -> bool {
        self.machine.closes.borrow_mut().push("close window");
        self.ended = true;
        true
    }

    fn terminate(&mut self) {
        self.machine.closes.borrow_mut().push("terminate");
        self.ended = true;
    }

    fn kill(&mut self) {
        self.machine.closes.borrow_mut().push("kill");
        self.ended = true;
    }
}
