//! A fixture home with watch folders in it, and an import pass run on it with a fake importer, a
//! fake clock and a fake notifier. Nothing here reads or writes a real home, Trash or systemd.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use emukeep_core::import::pass::{
    self, Clock, Found, Importer, Importers, Limits, Machine, Paths, Report, Request, Selection,
};
use emukeep_core::import::trash::Trash;
use emukeep_core::intent::{self, AdapterKind, Intent, NativeKey, SemanticEntry, TargetCatalog};
use emukeep_core::notify::{Notify, Urgency};

/// 2026-12-24T10:00:00 UTC: the moment every run starts at.
pub const START: u64 = 1_798_106_400;

pub fn start() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(START)
}

/// A clock that only moves when it is slept on. A run that sleeps past `limit` is a run that did
/// not stop, and panics instead of hanging the suite.
pub struct FakeClock {
    elapsed: Cell<Duration>,
    sleeps: Cell<u32>,
    limit: u32,
    /// Called on every sleep with the time it ends at: what a download still being written does.
    on_sleep: RefCell<Box<dyn Fn(SystemTime)>>,
}

impl FakeClock {
    pub fn new() -> Self {
        Self {
            elapsed: Cell::new(Duration::ZERO),
            sleeps: Cell::new(0),
            limit: 100_000,
            on_sleep: RefCell::new(Box::new(|_| {})),
        }
    }

    pub fn on_sleep(&self, hook: impl Fn(SystemTime) + 'static) {
        *self.on_sleep.borrow_mut() = Box::new(hook);
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed.get()
    }

    pub fn sleeps(&self) -> u32 {
        self.sleeps.get()
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        start() + self.elapsed.get()
    }

    fn sleep(&self, time: Duration) {
        self.sleeps.set(self.sleeps.get() + 1);
        assert!(
            self.sleeps.get() < self.limit,
            "the run never stopped waiting"
        );
        self.elapsed.set(self.elapsed.get() + time);
        (self.on_sleep.borrow())(self.now());
    }
}

/// What a notification said.
#[derive(Default)]
pub struct Notes(pub RefCell<Vec<(Urgency, String, String)>>);

impl Notify for Notes {
    fn notify(&self, urgency: Urgency, title: &str, body: &str) {
        self.0
            .borrow_mut()
            .push((urgency, title.to_owned(), body.to_owned()));
    }
}

/// Sets the time a file or folder was last changed.
pub fn changed_at(path: &Path, at: SystemTime) {
    File::open(path)
        .expect("open")
        .set_modified(at)
        .expect("set the time");
}

/// An importer that reads what an item is called: `.ok` is imported, `.dup` already in the
/// library, `.bad` recognised and failed, `.stop` interrupted, anything else not recognised. It
/// notes what it was asked, and when (by the clock's reading).
pub struct Fake {
    pub seen: Rc<RefCell<Vec<(String, String, Duration)>>>,
    clock: Rc<FakeClock>,
}

impl Importer for Fake {
    fn import(&self, tree: &Path, title: &str, _: &dyn Fn() -> bool) -> Vec<Found> {
        let name = tree
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        self.seen
            .borrow_mut()
            .push((name.clone(), title.to_owned(), self.clock.elapsed()));
        found_in(tree)
    }
}

/// What the fake finds in `tree`: by the extension of the file, or of each file in a folder. What
/// it imports from inside a folder it takes away, as an importer that moves files does.
pub fn found_in(tree: &Path) -> Vec<Found> {
    if tree.is_dir() {
        let mut inner: Vec<PathBuf> = fs::read_dir(tree)
            .expect("list")
            .map(|entry| entry.expect("entry").path())
            .collect();
        inner.sort();
        return inner.iter().flat_map(|path| found_inside(path)).collect();
    }
    found_one(tree)
}

fn found_inside(path: &Path) -> Vec<Found> {
    if path.is_dir() {
        return found_in(path);
    }
    let found = found_one(path);
    if matches!(
        found.first(),
        Some(Found::Imported(_) | Found::AlreadyInLibrary(_))
    ) {
        fs::remove_file(path).expect("take the file away");
    }
    found
}

fn found_one(file: &Path) -> Vec<Found> {
    let name = file
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("ok") => vec![Found::Imported(format!("imported {name}"))],
        Some("dup") => vec![Found::AlreadyInLibrary(format!(
            "{name} (already in library)"
        ))],
        Some("bad") => vec![Found::Failed {
            path: file.to_owned(),
            reason: format!("{name} is broken"),
        }],
        Some("stop") => vec![Found::Interrupted],
        _ => Vec::new(),
    }
}

/// A `7z` that stands in for the real one. Its archives are text: each line names a file to make
/// in the folder it is asked to extract into, and a line `TRUNCATED` is the archive that ends
/// early, as 7-Zip 26.06 reports it (exit 2). Every call is noted in `calls`. Commands inside
/// are called by absolute path, as a fixture PATH hides the rest.
pub struct Fake7z {
    pub program: PathBuf,
    pub calls: PathBuf,
}

pub fn fake_7z(dir: &Path, extra: &str) -> Fake7z {
    let program = dir.join("7z");
    let calls = dir.join("7z-calls");
    emukeep_testkit::write_executable(
        &program,
        format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$*\" >> {calls}\n\
             out=\"${{3#-o}}\"\n\
             archive=\"$4\"\n\
             {extra}\n\
             while read -r name; do\n\
               if [ \"$name\" = TRUNCATED ]; then\n\
                 printf 'ERRORS:\\nUnexpected end of archive\\n' >&2\n\
                 exit 2\n\
               fi\n\
               [ -n \"$name\" ] && : > \"$out/$name\"\n\
             done < \"$archive\"\n",
            calls = calls.display()
        ),
    );
    Fake7z { program, calls }
}

struct FakeCatalog;

impl TargetCatalog for FakeCatalog {
    fn kind(&self, _: &str) -> Option<AdapterKind> {
        None
    }

    fn semantic_keys(&self, _: &str, _: SemanticEntry<'_>) -> Vec<NativeKey> {
        Vec::new()
    }
}

pub fn intent_of(toml: &str) -> Intent {
    let dir = tempfile::tempdir().expect("intent dir");
    fs::write(dir.path().join("emukeep.toml"), toml).expect("write the intent");
    intent::load(dir.path(), &FakeCatalog).expect("the intent loads")
}

pub struct Rig {
    dir: tempfile::TempDir,
}

impl Rig {
    pub fn new() -> Self {
        let rig = Self {
            dir: tempfile::tempdir().expect("home"),
        };
        fs::create_dir_all(rig.home()).expect("home");
        rig
    }

    pub fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    pub fn state(&self) -> PathBuf {
        self.dir.path().join("state/emukeep")
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.home().join(relative)
    }

    pub fn watch(&self, system: &str) -> PathBuf {
        self.path(&format!("Downloads/{system}"))
    }

    /// A file in the system's watch folder, last changed `age` ago (an hour: long settled).
    pub fn put_aged(&self, system: &str, name: &str, text: &str, age: Duration) -> PathBuf {
        let path = self.watch(system).join(name);
        fs::create_dir_all(path.parent().expect("a parent")).expect("watch folder");
        fs::write(&path, text).expect("fixture file");
        changed_at(&path, start() - age);
        path
    }

    pub fn put(&self, system: &str, name: &str, text: &str) -> PathBuf {
        self.put_aged(system, name, text, Duration::from_secs(3600))
    }

    /// The names in a folder of the home, sorted; empty when it is not there.
    pub fn names(&self, relative: &str) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(self.path(relative))
            .map(|entries| {
                entries
                    .map(|entry| {
                        entry
                            .expect("entry")
                            .file_name()
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        found
    }

    pub fn trashed(&self) -> Vec<String> {
        self.names(".local/share/Trash/files")
    }

    pub fn failed(&self, system: &str) -> Vec<String> {
        self.names(&format!("Downloads/emu-import-failed/{system}"))
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.state().join("import.log")).unwrap_or_default()
    }

    pub fn go(&self) -> Go<'_> {
        let clock = Rc::new(FakeClock::new());
        Go {
            rig: self,
            clock: Rc::clone(&clock),
            importers: None,
            intent: String::new(),
            extractor: None,
            notes: Some(Rc::new(Notes::default())),
            seen: Rc::default(),
            interrupted: Box::new(|| false),
            limits: Limits::default(),
            selection: None,
        }
    }
}

/// One run, set up and then started.
pub struct Go<'a> {
    rig: &'a Rig,
    pub clock: Rc<FakeClock>,
    importers: Option<Importers>,
    intent: String,
    extractor: Option<PathBuf>,
    pub notes: Option<Rc<Notes>>,
    pub seen: Rc<RefCell<Vec<(String, String, Duration)>>>,
    interrupted: Box<dyn Fn() -> bool>,
    limits: Limits,
    selection: Option<(Vec<PathBuf>, Option<String>)>,
}

impl Go<'_> {
    /// The fake importer for these systems.
    #[must_use]
    pub fn importing(mut self, systems: &[&str]) -> Self {
        let mut importers = Importers::none();
        for system in systems {
            importers = importers.with(
                system,
                Fake {
                    seen: Rc::clone(&self.seen),
                    clock: Rc::clone(&self.clock),
                },
            );
        }
        self.importers = Some(importers);
        self
    }

    #[must_use]
    pub fn importers(mut self, importers: Importers) -> Self {
        self.importers = Some(importers);
        self
    }

    #[must_use]
    pub fn intent(mut self, toml: &str) -> Self {
        toml.clone_into(&mut self.intent);
        self
    }

    #[must_use]
    pub fn extractor(mut self, program: &Path) -> Self {
        self.extractor = Some(program.to_owned());
        self
    }

    #[must_use]
    pub fn without_notify_send(mut self) -> Self {
        self.notes = None;
        self
    }

    #[must_use]
    pub fn interrupted_when(mut self, flag: impl Fn() -> bool + 'static) -> Self {
        self.interrupted = Box::new(flag);
        self
    }

    #[must_use]
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Import these paths now, in the watch folder they are in or in `system`.
    #[must_use]
    pub fn paths(mut self, paths: &[&Path], system: Option<&str>) -> Self {
        self.selection = Some((
            paths.iter().map(|path| (*path).to_owned()).collect(),
            system.map(str::to_owned),
        ));
        self
    }

    pub fn run(&self) -> Report {
        let home = self.rig.home();
        let trash_home = home.join(".local/share/Trash");
        let device = |_: &Path| Some(1);
        let now = || start();
        let trash = Trash::at(&trash_home, 1000, &device, &now);
        let no_importers = Importers::none();
        let importers = self.importers.as_ref().unwrap_or(&no_importers);
        let lock = self.rig.state().join("import.lock");
        let log = self.rig.state().join("import.log");
        let selection = match &self.selection {
            Some((paths, system)) => Selection::Items {
                paths,
                system: system.as_deref(),
            },
            None => Selection::Watching,
        };
        pass::run(
            &intent_of(&self.intent),
            &Machine {
                importers,
                clock: &*self.clock,
                trash: &trash,
                extractor: self.extractor.as_deref(),
                notify: self.notes.as_deref().map(|notes| notes as &dyn Notify),
                interrupted: &*self.interrupted,
                merge: None,
                limits: self.limits,
            },
            &Request {
                paths: Paths {
                    home: &home,
                    lock: &lock,
                    log: &log,
                },
                selection,
            },
        )
    }
}
