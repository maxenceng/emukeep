//! A fixture home for Wii U imports: ES-DE with its ROM folder and a custom `wiiu` system that
//! lists `.wiiu`, and Cemu as an AppImage whose `settings.xml` names an MLC and a game path.
//! Nothing here reads or writes a real home.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host, ProcessList};
use emukeep_core::import::pass::{Found, Importer};
use emukeep_core::import::wiiu::WiiuImporter;
use emukeep_testkit::wiiu::{app_xml, meta_xml, tmd};

use super::ps3::Running;

pub struct WiiuHome {
    root: PathBuf,
    /// Holds `root` when this home made it.
    _dir: Option<tempfile::TempDir>,
}

/// A custom `wiiu` system as the example ships it, listing `.wiiu` and not `.tmd`.
const CUSTOM_SYSTEM: &str = "<systemList><system><name>wiiu</name><fullname>Nintendo Wii U</fullname><path>%ROMPATH%/wiiu</path><extension>.rpx .RPX .wua .WUA .wud .WUD .wuhb .WUHB .wux .WUX .wiiu .WIIU</extension><command label=\"Cemu (emukeep)\">emukeep launch cemu -- -f -g %ROM%</command><command label=\"Cemu title id (emukeep)\">emukeep launch cemu -- -f -t %INJECT%=%BASENAME%.wiiu</command><platform>wiiu</platform><theme>wiiu</theme></system></systemList>";

/// The title id of the base game the fixtures use, and the folders it and its update live in.
pub const GAME: &str = "0005000010101c00";
pub const UPDATE: &str = "0005000e10101c00";
pub const DLC: &str = "0005000c10101c00";

impl WiiuHome {
    /// ES-DE with `roms/wiiu` (its custom system lists `.wiiu`), and Cemu as an AppImage with
    /// `mlc01/` and `wiiu-games/` of the home as its MLC and game path.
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
        home.write("ES-DE/custom_systems/es_systems.xml", CUSTOM_SYSTEM);
        fs::create_dir_all(home.path("roms/wiiu")).expect("roms");
        fs::create_dir_all(home.path("mlc01")).expect("mlc");
        fs::create_dir_all(home.path("wiiu-games")).expect("games");
        home.write("Applications/Cemu.AppImage", "");
        home.cemu_settings(Some("mlc01"), &["wiiu-games"]);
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

    /// Cemu's `settings.xml`: `mlc` and these game paths, all folders of the home (`mlc` empty
    /// when `None`).
    pub fn cemu_settings(&self, mlc: Option<&str>, game_paths: &[&str]) {
        let root = self.home().display().to_string();
        let mlc = mlc.map_or_else(String::new, |mlc| format!("{root}/{mlc}"));
        let entries: String = game_paths
            .iter()
            .map(|path| format!("<Entry>{root}/{path}</Entry>"))
            .collect();
        self.write(
            ".config/Cemu/settings.xml",
            &format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n    <logflag>0</logflag>\n    <mlc_path>{mlc}</mlc_path>\n    <GamePaths>{entries}</GamePaths>\n</content>\n"
            ),
        );
    }

    /// Cemu is gone.
    pub fn without_cemu(&self) {
        fs::remove_file(self.path("Applications/Cemu.AppImage")).expect("remove");
    }

    /// ES-DE's `wiiu` system is the one it ships, which does not list `.wiiu`.
    pub fn without_the_custom_system(&self) {
        fs::remove_file(self.path("ES-DE/custom_systems/es_systems.xml")).expect("remove");
    }

    /// ES-DE's custom `wiiu` system lists `.wiiu` but has no command to start one by its title id.
    pub fn without_the_title_id_command(&self) {
        let system = CUSTOM_SYSTEM.replace("label=\"Cemu title id (emukeep)\"", "label=\"Other\"");
        self.write("ES-DE/custom_systems/es_systems.xml", &system);
    }

    /// ES-DE's game list of the `wiiu` system.
    pub fn gamelist(&self) -> String {
        self.read("ES-DE/gamelists/wiiu/gamelist.xml")
    }

    pub fn registry(&self) -> AdapterRegistry {
        AdapterRegistry::on(Host::at(self.home()))
    }

    /// A file in the wiiu watch folder.
    pub fn download(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(&format!("Downloads/wiiu/{name}"));
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(&path, bytes).expect("write a download");
        path
    }

    /// A decrypted folder in the wiiu watch folder: `code/app.xml` and `meta/meta.xml`, a
    /// `code/<name>.rpx` unless `rpx` is false, and a file of content.
    pub fn folder_download(
        &self,
        name: &str,
        id: &str,
        version: u32,
        long_name: &str,
        rpx: bool,
    ) -> PathBuf {
        let root = format!("Downloads/wiiu/{name}");
        self.write(&format!("{root}/code/app.xml"), &app_xml(id, version));
        self.write(&format!("{root}/meta/meta.xml"), &meta_xml(long_name));
        self.write(&format!("{root}/content/data.bin"), &format!("v{version}"));
        if rpx {
            self.write(&format!("{root}/code/Game.rpx"), "rpx");
        }
        self.path(&root)
    }

    /// A NUS dump in the wiiu watch folder: `title.tmd`, one `.app`, and `title.tik` unless
    /// `ticket` is false.
    pub fn dump_download(&self, name: &str, id: &str, version: u16, ticket: bool) -> PathBuf {
        let root = format!("Downloads/wiiu/{name}");
        self.write_bytes(&format!("{root}/title.tmd"), &tmd(id, version, 2));
        self.write(&format!("{root}/00000000.app"), &format!("v{version}"));
        if ticket {
            self.write(&format!("{root}/title.tik"), "ticket");
        }
        self.path(&root)
    }

    /// A title installed in the MLC at `version`, its `code/` holding `old.rpx`.
    pub fn installed_title(&self, id: &str, version: u32) {
        let root = format!("mlc01/usr/title/{}/{}", &id[..8], &id[8..]);
        self.write(&format!("{root}/code/app.xml"), &app_xml(id, version));
        self.write(&format!("{root}/code/old.rpx"), "old");
    }

    /// A NUS dump kept in the game path as `name`.
    pub fn installed_dump(&self, name: &str, id: &str, version: u16) {
        self.write_bytes(
            &format!("wiiu-games/{name}/title.tmd"),
            &tmd(id, version, 2),
        );
        self.write(&format!("wiiu-games/{name}/00000000.app"), "old dump");
    }

    pub fn importer(&self) -> WiiuImporter {
        self.importer_with(Box::new(Running(Vec::new())))
    }

    pub fn importer_with(&self, processes: Box<dyn ProcessList>) -> WiiuImporter {
        WiiuImporter::new(self.registry(), processes)
    }

    /// Imports `path` as the pass would, its download called `title`.
    pub fn import(&self, path: &Path, title: &str) -> Vec<Found> {
        self.importer().import(path, title, &|| false)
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
