//! A fixture home for PS4 imports: ES-DE with its ROM folder, shadPS4 as an AppImage whose
//! `config.json` names `games/` and `dlc/`, and a stand-in `ps4-pkg-tool`. Nothing here reads or
//! writes a real home.
//!
//! The stand-in tool notes its arguments, does what [`Tool`] says and exits as it says. Its
//! scripts use absolute paths: under a fixture `PATH` a bare `sleep` is not found.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host, ProcessList};
use emukeep_core::import::pass::{Found, Importer};
use emukeep_core::import::ps4::{Options, Ps4Importer};
use emukeep_testkit::ps4::{DLC, GAME, UPDATE, param_sfo};

use super::ps3::Running;

pub struct Ps4Home {
    root: PathBuf,
    /// Holds `root` when this home made it.
    _dir: Option<tempfile::TempDir>,
}

/// Files by path and bytes.
pub type Files<'a> = &'a [(&'a str, &'a [u8])];

/// What the stand-in `ps4-pkg-tool` does.
pub enum Tool<'a> {
    /// Extracts the folder `name` holding `files` (path and bytes) into the output folder, prints
    /// `Extraction complete` and exits 0.
    Extracts { name: &'a str, files: Files<'a> },
    /// Extracts, for each package called so (its file name), the folder `name` holding `files`.
    PerPackage(&'a [(&'a str, &'a str, Files<'a>)]),
    /// Prints `says` (nothing when empty) and exits with `code`, extracting nothing.
    Exits { code: i32, says: &'a str },
    /// Never finishes.
    Hangs,
}

impl Ps4Home {
    /// ES-DE with `roms/ps4`, shadPS4 as an AppImage with `games/` and `dlc/`.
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
        fs::create_dir_all(home.path("roms/ps4")).expect("roms");
        fs::create_dir_all(home.path("games")).expect("games");
        fs::create_dir_all(home.path("dlc")).expect("dlc");
        home.write("Applications/Shadps4-qt.AppImage", "");
        home.shadps4_config(&[("games", true)], Some("dlc"));
        home.tool(&Tool::Exits {
            code: 1,
            says: "nothing was planned",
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

    /// shadPS4's `config.json`: these install dirs (a folder of the home and whether it is
    /// enabled) and addon dir, also folders of the home.
    pub fn shadps4_config(&self, install_dirs: &[(&str, bool)], addon: Option<&str>) {
        let root = self.home().display().to_string();
        let dirs: Vec<String> = install_dirs
            .iter()
            .map(|(dir, enabled)| format!("{{\"enabled\": {enabled}, \"path\": \"{root}/{dir}\"}}"))
            .collect();
        let addon = addon.map_or_else(String::new, |dir| {
            format!(", \"addon_install_dir\": \"{root}/{dir}\"")
        });
        self.write(
            ".local/share/shadPS4/config.json",
            &format!(
                "{{\"General\": {{\"install_dirs\": [{}]{addon}}}}}",
                dirs.join(", ")
            ),
        );
    }

    /// shadPS4 is gone.
    pub fn without_shadps4(&self) {
        fs::remove_file(self.path("Applications/Shadps4-qt.AppImage")).expect("remove");
    }

    /// What the stand-in `ps4-pkg-tool` does from now on.
    pub fn tool(&self, tool: &Tool<'_>) {
        let plan = match tool {
            Tool::Extracts { name, files } => {
                let stage = self.path("fake/stage");
                let _ = fs::remove_dir_all(&stage);
                for (relative, bytes) in *files {
                    self.write_bytes(&format!("fake/stage/{name}/{relative}"), bytes);
                }
                fs::create_dir_all(stage.join(name)).expect("stage");
                format!(
                    "/bin/cp -R '{}/.' \"$2/\"\nprintf 'Extraction complete\\n'\nexit 0\n",
                    stage.display()
                )
            }
            Tool::PerPackage(each) => {
                let stage = self.path("fake/stage");
                let _ = fs::remove_dir_all(&stage);
                let mut cases = String::new();
                for (package, name, files) in *each {
                    for (relative, bytes) in *files {
                        self.write_bytes(&format!("fake/stage/{package}/{name}/{relative}"), bytes);
                    }
                    cases.push_str(&format!(
                        "  '{package}') /bin/cp -R '{}/{package}/.' \"$2/\" ;;\n",
                        stage.display()
                    ));
                }
                format!(
                    "case \"$(/usr/bin/basename \"$1\")\" in\n{cases}esac\nprintf 'Extraction complete\\n'\nexit 0\n"
                )
            }
            Tool::Exits { code, says } => {
                let says = if says.is_empty() {
                    String::new()
                } else {
                    format!("printf '%s\\n' '{says}'\n")
                };
                format!("{says}exit {code}\n")
            }
            Tool::Hangs => "exec /bin/sleep 600\n".to_owned(),
        };
        self.write("fake/plan", &plan);
        self.write_tool();
    }

    fn write_tool(&self) {
        emukeep_testkit::write_executable(
            &self.tool_path(),
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{calls}'\n. '{plan}'\n",
                calls = self.path("fake/calls").display(),
                plan = self.path("fake/plan").display(),
            ),
        );
    }

    pub fn tool_path(&self) -> PathBuf {
        self.path("fake/ps4-pkg-tool")
    }

    /// The argument lines of every extraction the tool was asked for.
    pub fn tool_calls(&self) -> Vec<String> {
        self.read("fake/calls").lines().map(str::to_owned).collect()
    }

    pub fn registry(&self) -> AdapterRegistry {
        AdapterRegistry::on(Host::at(self.home()))
    }

    /// A file in the ps4 watch folder.
    pub fn download(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(&format!("Downloads/ps4/{name}"));
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(&path, bytes).expect("write a download");
        path
    }

    /// An extracted folder in the ps4 watch folder: `param.sfo` and, for a game or an update,
    /// `eboot.bin`.
    fn folder(&self, name: &str, sfo: &[u8], eboot: bool) -> PathBuf {
        let root = format!("Downloads/ps4/{name}");
        self.write_bytes(&format!("{root}/sce_sys/param.sfo"), sfo);
        if eboot {
            self.write(&format!("{root}/eboot.bin"), "eboot");
        }
        self.path(&root)
    }

    pub fn game_download(&self, name: &str, id: &str, title: &str, version: &str) -> PathBuf {
        let content = format!("EP9000-{id}_00-GAME{id}0000EU");
        self.folder(
            name,
            &param_sfo(id, GAME, title, Some(&content), Some(version)),
            true,
        )
    }

    pub fn update_download(&self, name: &str, id: &str, title: &str, version: &str) -> PathBuf {
        let content = format!("EP9000-{id}_00-GAME{id}0000EU");
        self.folder(
            name,
            &param_sfo(id, UPDATE, title, Some(&content), Some(version)),
            true,
        )
    }

    pub fn dlc_download(&self, name: &str, id: &str, content_id: Option<&str>) -> PathBuf {
        self.folder(
            name,
            &param_sfo(id, DLC, "Some DLC", content_id, None),
            false,
        )
    }

    /// A game installed in `games/`.
    pub fn installed_game(&self, id: &str, version: &str) {
        self.write_bytes(
            &format!("games/{id}/sce_sys/param.sfo"),
            &param_sfo(id, GAME, "Installed", None, Some(version)),
        );
        self.write(&format!("games/{id}/eboot.bin"), "eboot");
    }

    /// An update installed beside its game, with `version` in its `param.sfo` (none when `None`).
    pub fn installed_update(&self, id: &str, version: Option<&str>) {
        self.write_bytes(
            &format!("games/{id}-UPDATE/sce_sys/param.sfo"),
            &param_sfo(id, UPDATE, "Installed", None, version),
        );
        self.write(&format!("games/{id}-UPDATE/eboot.bin"), "old eboot");
    }

    /// The importer with `options`, and nothing running.
    pub fn importer(&self, options: Options) -> Ps4Importer {
        self.importer_with(options, Box::new(Running(Vec::new())))
    }

    pub fn importer_with(&self, options: Options, processes: Box<dyn ProcessList>) -> Ps4Importer {
        Ps4Importer::new(self.registry(), processes, options)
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

    /// The `ps4` game list.
    pub fn gamelist(&self) -> String {
        self.read("ES-DE/gamelists/ps4/gamelist.xml")
    }

    /// The options with the stand-in tool.
    pub fn options(&self) -> Options {
        Options::new(Ok(self.tool_path()), |_| Ok(u64::MAX))
    }
}

/// Options with no `ps4-pkg-tool`.
pub fn no_tool() -> Options {
    Options::new(Err("ps4-pkg-tool is not on PATH".to_owned()), |_| {
        Ok(u64::MAX)
    })
}

/// Makes `path` and all in it last changed an hour before the start of a fake-clock run, as a
/// download that has long settled.
pub fn settled(path: &Path) {
    use super::pass::{changed_at, start};
    let at = start() - std::time::Duration::from_secs(3600);
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("list") {
            settled(&entry.expect("entry").path());
        }
    }
    changed_at(path, at);
}
