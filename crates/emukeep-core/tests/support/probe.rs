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
}

impl Machine {
    pub fn new(behaviour: impl Fn(&BTreeMap<String, String>) + 'static) -> Rc<Self> {
        Rc::new(Self {
            now: Cell::new(Duration::ZERO),
            behaviour: Box::new(behaviour),
            wrote: Cell::new(false),
            launches: RefCell::new(Vec::new()),
            sandbox: RefCell::new(None),
        })
    }
}

/// The variables a launch sets, whether as the environment or as a Flatpak's `--env=`.
pub fn variables(launch: &Launch) -> BTreeMap<String, String> {
    let mut vars: BTreeMap<String, String> = launch.env.iter().cloned().collect();
    for arg in &launch.args {
        if let Some((name, value)) = arg.strip_prefix("--env=").and_then(|s| s.split_once('=')) {
            vars.insert(name.to_owned(), value.to_owned());
        }
    }
    vars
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
        self.0.wrote.set(true);
        Ok(Box::new(Build { ended: false }))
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
    fn written(&mut self, _: Duration) -> bool {
        self.0.wrote.get()
    }
}

struct Build {
    ended: bool,
}

impl Running for Build {
    fn exit(&mut self) -> Option<Exit> {
        self.ended.then_some(Exit { code: Some(0) })
    }

    fn window_up(&mut self) -> bool {
        true
    }

    fn close_window(&mut self) -> bool {
        self.ended = true;
        true
    }

    fn terminate(&mut self) {
        self.ended = true;
    }

    fn kill(&mut self) {
        self.ended = true;
    }
}
