//! A fixture home with ES-DE's folders in it: ROMs, media and game lists under a fake `$HOME`,
//! and a `merge-discs` run on it. Nothing here reads or writes a real ES-DE.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host, ProcessList};
use emukeep_core::import::{self, Machine, Report, Request};
use emukeep_core::intent;

pub struct Rig {
    dir: tempfile::TempDir,
}

/// What the machine runs, or that it cannot say.
pub struct Running(pub Option<Vec<&'static str>>);

impl ProcessList for Running {
    fn process_names(&self) -> io::Result<Vec<String>> {
        match &self.0 {
            Some(names) => Ok(names.iter().map(|n| (*n).to_owned()).collect()),
            None => Err(io::Error::other("no /proc here")),
        }
    }

    fn flatpak_apps(&self) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn executables(&self) -> io::Result<Vec<PathBuf>> {
        match &self.0 {
            Some(_) => Ok(Vec::new()),
            None => Err(io::Error::other("no /proc here")),
        }
    }
}

impl Rig {
    /// A home whose ES-DE keeps its ROMs in `roms/` and its media in `media/` of it.
    pub fn new() -> Self {
        let rig = Self {
            dir: tempfile::tempdir().expect("temp dir"),
        };
        let home = rig.home().to_string_lossy().into_owned();
        rig.write(
            "ES-DE/settings/es_settings.xml",
            &format!(
                "<?xml version=\"1.0\"?>\n<string name=\"MediaDirectory\" value=\"{home}/media\" />\n<string name=\"ROMDirectory\" value=\"{home}/roms\" />\n"
            ),
        );
        fs::create_dir_all(rig.home().join("roms")).expect("roms");
        rig
    }

    pub fn home(&self) -> &Path {
        self.dir.path()
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.home().join(relative)
    }

    pub fn write(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(path, text).expect("write a file");
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).expect("read a file")
    }

    pub fn exists(&self, relative: &str) -> bool {
        self.path(relative).symlink_metadata().is_ok()
    }

    /// A ROM file, holding its own name.
    pub fn rom(&self, system: &str, file: &str) {
        self.write(&format!("roms/{system}/{file}"), file);
    }

    pub fn media(&self, system: &str, kind: &str, file: &str) {
        self.write(&format!("media/{system}/{kind}/{file}"), file);
    }

    /// The system's game list, with its alternative emulator when `emulator` is given.
    pub fn gamelist(&self, system: &str, emulator: Option<&str>, games: &[(&str, &str)]) {
        self.write(
            &format!("ES-DE/gamelists/{system}/gamelist.xml"),
            &gamelist(emulator, games),
        );
    }

    pub fn run(&self, intent: &str, dry_run: bool) -> Report {
        self.run_with(intent, dry_run, false, &Running(Some(Vec::new())), &|| {
            false
        })
    }

    pub fn run_with(
        &self,
        intent_toml: &str,
        dry_run: bool,
        force: bool,
        processes: &dyn ProcessList,
        interrupted: &dyn Fn() -> bool,
    ) -> Report {
        self.run_files(
            &[("emukeep.toml", intent_toml)],
            dry_run,
            force,
            processes,
            interrupted,
        )
    }

    /// A run with an intent dir of these files.
    pub fn run_files(
        &self,
        files: &[(&str, &str)],
        dry_run: bool,
        force: bool,
        processes: &dyn ProcessList,
        interrupted: &dyn Fn() -> bool,
    ) -> Report {
        let host = Host {
            path: vec![self.path("usr/bin")],
            ..Host::at(self.home())
        };
        let registry = AdapterRegistry::on(host);
        let intent_dir = tempfile::tempdir().expect("temp dir");
        for (name, text) in files {
            let path = intent_dir.path().join(name);
            fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
            fs::write(path, text).expect("write the intent");
        }
        let loaded = intent::load(intent_dir.path(), &registry).unwrap_or_else(|problems| {
            panic!(
                "the intent is refused: {:?}",
                problems.iter().map(ToString::to_string).collect::<Vec<_>>()
            )
        });
        import::merge_discs(
            &loaded,
            &Machine {
                registry: &registry,
                processes,
                interrupted,
            },
            &Request {
                dry_run,
                force,
                backups: &self.path("backups"),
            },
        )
    }
}

/// A `gamelist.xml` as ES-DE writes one: tab-indented, with its alternative emulator before the list.
pub fn gamelist(emulator: Option<&str>, games: &[(&str, &str)]) -> String {
    let mut text = String::from("<?xml version=\"1.0\"?>\n");
    if let Some(label) = emulator {
        text.push_str(&format!(
            "<alternativeEmulator>\n\t<label>{label}</label>\n</alternativeEmulator>\n"
        ));
    }
    if games.is_empty() {
        text.push_str("<gameList />\n");
        return text;
    }
    text.push_str("<gameList>\n");
    for (path, name) in games {
        text.push_str(&format!(
            "\t<game>\n\t\t<path>./{path}</path>\n\t\t<name>{name}</name>\n\t\t<desc>About {name}</desc>\n\t</game>\n"
        ));
    }
    text.push_str("</gameList>\n");
    text
}

/// RetroArch as a native install with the Beetle PSX core, its saves in `saves/` of the home and
/// `extra` appended to its `retroarch.cfg`.
pub fn retroarch(rig: &Rig, extra: &str) {
    let home = rig.home().display();
    rig.write(
        "usr/bin/retroarch",
        "\0%s: %s\n[INFO] Version: 1.22.2\n[INFO] Git: %s\n[INFO] Built: %s\n\0",
    );
    rig.write(
        ".config/retroarch/retroarch.cfg",
        &format!(
            "savefile_directory = \"{home}/saves\"\nsavestate_directory = \"{home}/saves\"\n{extra}"
        ),
    );
    rig.write(
        "usr/share/libretro/info/mednafen_psx_libretro.info",
        "display_name = \"Sony - PlayStation (Beetle PSX)\"\ncorename = \"Beetle PSX\"\n",
    );
}
