//! A fixture home for PS3 imports: ES-DE with its ROM folder, RPCS3 as an AppImage whose
//! `vfs.yml` puts `dev_hdd0` at `hdd0/`, and stand-ins for RPCS3, PS3Dec and `7z`. Nothing here
//! reads or writes a real home.
//!
//! The stand-in RPCS3 answers `--version` with what [`Ps3Home::rpcs3_version`] set, and an install
//! (`--headless --installpkg <folder>`) by copying each licence of 16 bytes or more in the folder
//! into `exdata`, noting what the folder held, doing what [`Install`] says and exiting 134, as
//! build 19759 does whether or not it installed anything.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host, ProcessList};
use emukeep_core::import::pass::{Found, Importer};
use emukeep_core::import::ps3::{Options, Ps3Importer, Waits};

pub struct Ps3Home {
    root: PathBuf,
    /// Holds `root` when this home made it.
    _dir: Option<tempfile::TempDir>,
}

/// What the stand-in RPCS3 does when asked to install.
pub enum Install<'a> {
    /// Installs the game `id` with this `PARAM.SFO`, with an `EBOOT.BIN` when `eboot`.
    Game {
        id: &'a str,
        sfo: &'a [u8],
        eboot: bool,
    },
    /// Writes into the folder of `id` without a `PARAM.SFO`: content over a game.
    Content { id: &'a str },
    /// Installs nothing, and logs this error as RPCS3 does.
    Nothing { error: &'a str },
    /// Never finishes.
    Hangs,
}

impl Ps3Home {
    /// ES-DE with `roms/ps3`, RPCS3 0.0.42-19759 as an AppImage with `dev_hdd0` at `hdd0/`.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp home");
        Self::build(dir.path().to_owned(), Some(dir))
    }

    /// The same, in the home of another fixture.
    pub fn in_home(home: &Path) -> Self {
        Self::build(home.to_owned(), None)
    }

    fn build(root: PathBuf, dir: Option<tempfile::TempDir>) -> Self {
        let home = Self { root, _dir: dir };
        let root = home.home().display().to_string();
        home.write(
            "ES-DE/settings/es_settings.xml",
            &format!(
                "<?xml version=\"1.0\"?>\n<string name=\"ROMDirectory\" value=\"{root}/roms\" />\n"
            ),
        );
        fs::create_dir_all(home.path("roms/ps3")).expect("roms");
        fs::create_dir_all(home.path("hdd0/game")).expect("dev_hdd0");
        fs::create_dir_all(home.path("hdd0/home/00000001/exdata")).expect("exdata");
        home.write(
            ".config/rpcs3/vfs.yml",
            &format!("$(EmulatorDir): \"\"\n/dev_hdd0/: {root}/hdd0/\n"),
        );
        home.rpcs3_version("RPCS3 0.0.42-19759-ffc50905 Alpha");
        home.install(&Install::Nothing {
            error: "PKG: nothing was planned",
        });
        home
    }

    pub fn home(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.home().join(relative)
    }

    pub fn write(&self, relative: &str, text: &str) {
        self.write_bytes(relative, text.as_bytes());
    }

    pub fn write_bytes(&self, relative: &str, bytes: &[u8]) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(path, bytes).expect("write a file");
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).unwrap_or_default()
    }

    /// What `rpcs3 --version` prints.
    pub fn rpcs3_version(&self, printed: &str) {
        self.write("fake/version", &format!("Debugger: 0\n{printed}\n"));
        self.write_rpcs3();
    }

    /// What `rpcs3 --version` writes to its error output.
    pub fn rpcs3_complains(&self, complaint: &str) {
        self.write("fake/complaint", &format!("{complaint}\n"));
    }

    /// What the next install does.
    pub fn install(&self, install: &Install<'_>) {
        let game = |id: &str| format!("{}/hdd0/game/{id}", self.home().display());
        let log = self.path(".cache/rpcs3/RPCS3.log");
        let plan = match install {
            Install::Game { id, sfo, eboot } => {
                self.write_bytes("fake/sfo", sfo);
                let eboot = if *eboot {
                    format!("printf 'SCE\\000eboot' > '{}/USRDIR/EBOOT.BIN'\n", game(id))
                } else {
                    String::new()
                };
                format!(
                    "/bin/mkdir -p '{game}/USRDIR'\n/bin/cp '{sfo}' '{game}/PARAM.SFO'\n{eboot}printf '·S 0:00:00.1 GUI: Successfully installed\\n' > '{log}'\n",
                    game = game(id),
                    sfo = self.path("fake/sfo").display(),
                    log = log.display()
                )
            }
            Install::Content { id } => format!(
                "/bin/mkdir -p '{game}/USRDIR'\nprintf 'dlc' > '{game}/USRDIR/DLC.EDAT'\n",
                game = game(id)
            ),
            Install::Nothing { error } => format!(
                "printf '·! 0:00:00.0 SYS: start\\n·E 0:00:00.060305 {error}\\n·E 0:00:00.060307 GUI: Cannot install invalid package\\n·! 0:00:00.1 SYS: end\\n' > '{}'\n",
                log.display()
            ),
            Install::Hangs => "exec /bin/sleep 600\n".to_owned(),
        };
        self.write("fake/plan", &plan);
    }

    fn write_rpcs3(&self) {
        fs::create_dir_all(self.path(".cache/rpcs3")).expect("cache");
        fs::create_dir_all(self.path("Applications")).expect("Applications");
        let exdata = self.path("hdd0/home/00000001/exdata");
        emukeep_testkit::write_executable(
            &self.path("Applications/rpcs3-v0.0.42.AppImage"),
            format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = --version ]; then /bin/cat '{version}'; [ -f '{complaint}' ] && /bin/cat '{complaint}' >&2; exit 0; fi\n\
                 printf '%s\\n' \"$*\" >> '{calls}'\n\
                 dir=\"$3\"\n\
                 /bin/ls \"$dir\" >> '{handed}'\n\
                 for file in \"$dir\"/*.rap; do\n\
                   [ -f \"$file\" ] && [ \"$(/usr/bin/wc -c < \"$file\")\" -ge 16 ] && /bin/cp \"$file\" '{exdata}/'\n\
                 done\n\
                 . '{plan}'\n\
                 exit 134\n",
                version = self.path("fake/version").display(),
                complaint = self.path("fake/complaint").display(),
                calls = self.path("fake/calls").display(),
                handed = self.path("fake/handed").display(),
                exdata = exdata.display(),
                plan = self.path("fake/plan").display(),
            ),
        );
    }

    /// The argument lines of every install RPCS3 was asked for.
    pub fn rpcs3_calls(&self) -> Vec<String> {
        lines(&self.read("fake/calls"))
    }

    /// The names of the files RPCS3 was handed, every install together.
    pub fn handed(&self) -> Vec<String> {
        lines(&self.read("fake/handed"))
    }

    /// RPCS3 is gone.
    pub fn without_rpcs3(&self) {
        fs::remove_file(self.path("Applications/rpcs3-v0.0.42.AppImage")).expect("remove");
    }

    pub fn registry(&self) -> AdapterRegistry {
        AdapterRegistry::on(Host::at(self.home()))
    }

    /// A file in the ps3 watch folder.
    pub fn download(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(&format!("Downloads/ps3/{name}"));
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(&path, bytes).expect("write a download");
        path
    }

    /// The importer with `options`, and nothing running.
    pub fn importer(&self, options: Options) -> Ps3Importer {
        self.importer_with(options, Box::new(Running(Vec::new())))
    }

    pub fn importer_with(&self, options: Options, processes: Box<dyn ProcessList>) -> Ps3Importer {
        Ps3Importer::new(self.registry(), processes, options)
    }

    /// Imports `path` as the pass would, its download called `title`.
    pub fn import(&self, options: Options, path: &Path, title: &str) -> Vec<Found> {
        self.importer(options).import(path, title, &|| false)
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

    /// The `ps3` game list.
    pub fn gamelist(&self) -> String {
        self.read("ES-DE/gamelists/ps3/gamelist.xml")
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

/// Options with no PS3Dec and no `7z`.
pub fn options() -> Options {
    Options {
        ps3dec: Err("PS3Dec is not on PATH".to_owned()),
        seven_zip: None,
        waits: Waits::default(),
    }
}

/// The processes that run, by name.
pub struct Running(pub Vec<&'static str>);

impl ProcessList for Running {
    fn process_names(&self) -> std::io::Result<Vec<String>> {
        Ok(self.0.iter().map(|name| (*name).to_owned()).collect())
    }

    fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn executables(&self) -> std::io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
}

/// A stand-in program that notes its arguments in `calls` and runs `body`.
pub struct Fake {
    pub program: PathBuf,
    pub calls: PathBuf,
}

impl Fake {
    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(&self.calls)
            .map(|text| lines(&text))
            .unwrap_or_default()
    }
}

/// A PS3Dec: `PS3Dec d key <key> <in> <out>`. `makes` is what it writes to `<out>`, when anything;
/// `fails` makes it say that and exit 1.
pub fn fake_ps3dec(home: &Ps3Home, makes: Option<&[u8]>, fails: Option<&str>) -> Fake {
    let program = home.path("fake/PS3Dec");
    let calls = home.path("fake/ps3dec-calls");
    let made = home.path("fake/ps3dec-made");
    let action = match (makes, fails) {
        (_, Some(said)) => format!("printf '%s\\n' '{said}' >&2; exit 1"),
        (Some(bytes), None) => {
            fs::write(&made, bytes).expect("what PS3Dec makes");
            format!("/bin/cp '{}' \"$5\"", made.display())
        }
        (None, None) => "exec /bin/sleep 600".to_owned(),
    };
    emukeep_testkit::write_executable(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{action}\n",
            calls.display()
        ),
    );
    Fake { program, calls }
}

/// A `7z` that extracts every image as the disc folder `folder` (copied from the home).
pub fn fake_7z(home: &Ps3Home, folder: &str) -> Fake {
    let program = home.path("fake/7z");
    let calls = home.path("fake/7z-calls");
    emukeep_testkit::write_executable(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{calls}'\nout=\"${{3#-o}}\"\n/bin/mkdir -p \"$out\"\n/bin/cp -R '{from}/.' \"$out/\"\n",
            calls = calls.display(),
            from = home.path(folder).display()
        ),
    );
    Fake { program, calls }
}
