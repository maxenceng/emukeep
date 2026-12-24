//! A fixture home for Switch imports: ES-DE with its ROM folder, and Eden as a native install with
//! an external content folder and keys. Nothing here reads or writes a real home.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host};

pub struct SwitchHome {
    dir: tempfile::TempDir,
}

const METAINFO: &str = "usr/share/metainfo/dev.eden_emu.eden.metainfo.xml";
const CONFIG: &str = ".config/eden/qt-config.ini";

impl SwitchHome {
    /// ES-DE with `roms/switch`, and Eden 0.2.1 (native) with `eden-content` as its one external
    /// content folder and a `prod.keys`.
    pub fn new() -> Self {
        let home = Self {
            dir: tempfile::tempdir().expect("temp dir"),
        };
        let root = home.home().display().to_string();
        home.write(
            "ES-DE/settings/es_settings.xml",
            &format!(
                "<?xml version=\"1.0\"?>\n<string name=\"ROMDirectory\" value=\"{root}/roms\" />\n"
            ),
        );
        fs::create_dir_all(home.path("roms/switch")).expect("roms");
        fs::create_dir_all(home.path("eden-content")).expect("content");
        home.write("usr/bin/eden", "");
        home.eden_version("v0.2.1");
        home.write(".local/share/eden/keys/prod.keys", "master_key_00 = 00\n");
        home.content_folders(&[&home.path("eden-content")]);
        home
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

    /// Sets the release Eden's metainfo lists: `v0.2.1`, `v0.2.2-rc0`.
    pub fn eden_version(&self, release: &str) {
        self.write(
            METAINFO,
            &format!(
                "<component><id>dev.eden_emu.eden</id><releases><release version=\"{release}\" date=\"2026-06-01\" /></releases></component>"
            ),
        );
    }

    /// Eden's external content folders, in order; none lists none.
    pub fn content_folders(&self, folders: &[&Path]) {
        let mut text = String::from("[UI]\nPaths\\gamedirs\\size=0\n");
        for (at, folder) in folders.iter().enumerate() {
            text.push_str(&format!(
                "Paths\\external_content_dirs\\{}\\path={}\n",
                at + 1,
                folder.display()
            ));
        }
        text.push_str(&format!(
            "Paths\\external_content_dirs\\size={}\n",
            folders.len()
        ));
        self.write(CONFIG, &text);
    }

    /// Eden is gone: no binary, so no install.
    pub fn without_eden(&self) {
        fs::remove_file(self.path("usr/bin/eden")).expect("remove eden");
        fs::remove_dir_all(self.path(".config/eden")).expect("remove its config");
    }

    /// ES-DE's `switch` system lists the compressed extensions too.
    pub fn esde_lists_compressed(&self) {
        self.write(
            "ES-DE/custom_systems/es_systems.xml",
            "<systemList><system><name>switch</name><path>%ROMPATH%/switch</path>\
             <extension>.nsp .NSP .xci .XCI .nsz .NSZ .xcz .XCZ</extension>\
             <command label=\"Eden\">eden %ROM%</command></system></systemList>",
        );
    }

    pub fn registry(&self) -> AdapterRegistry {
        AdapterRegistry::on(Host {
            path: vec![self.path("usr/bin")],
            ..Host::at(self.home())
        })
    }
}

use emukeep_core::import::pass::{Found, Importer};
use emukeep_core::import::switch::{Options, SwitchImporter};

impl SwitchHome {
    /// A file in the switch watch folder.
    pub fn download(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(&format!("Downloads/switch/{name}"));
        fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
        fs::write(&path, bytes).expect("write a download");
        path
    }

    /// The importer with `options`.
    pub fn importer(&self, options: Options) -> SwitchImporter {
        SwitchImporter::new(self.registry(), options)
    }

    /// Imports `path` as the pass would: the file, with its cleaned name.
    pub fn import(&self, options: Options, path: &Path) -> Vec<Found> {
        self.importer(options).import(path, "title", &|| false)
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

/// Options with no `nsz`.
pub fn options() -> Options {
    Options {
        keep_old_updates: false,
        nsz: Err("nsz is not on PATH".to_owned()),
    }
}
