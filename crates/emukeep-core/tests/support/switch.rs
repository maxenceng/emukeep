//! A fixture home for Switch imports: ES-DE with its ROM folder, and Eden as a native install with
//! an external content folder and keys. Nothing here reads or writes a real home.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{AdapterRegistry, Host};

pub struct SwitchHome {
    root: PathBuf,
    /// Holds `root` when this home made it.
    _dir: Option<tempfile::TempDir>,
}

const METAINFO: &str = "usr/share/metainfo/dev.eden_emu.eden.metainfo.xml";
const CONFIG: &str = ".config/eden/qt-config.ini";

impl SwitchHome {
    /// ES-DE with `roms/switch`, and Eden 0.2.1 (native) with `eden-content` as its one external
    /// content folder and a `prod.keys`.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        Self::build(dir.path().to_owned(), Some(dir))
    }

    /// The same, in the home of an import pass rig.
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
        fs::create_dir_all(home.path("roms/switch")).expect("roms");
        fs::create_dir_all(home.path("eden-content")).expect("content");
        home.write("usr/bin/eden", "");
        home.eden_version("v0.2.1");
        home.write(".local/share/eden/keys/prod.keys", "master_key_00 = 00\n");
        home.content_folders(&[&home.path("eden-content")]);
        home
    }

    pub fn home(&self) -> &Path {
        &self.root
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

/// A stand-in `nsz`. It notes its arguments in `calls`, and then does what `behaviour` says:
/// `Makes` writes `<stem>.<extension>` holding `produced` in the folder it is given with `-o`.
pub struct FakeNsz {
    pub program: PathBuf,
    pub calls: PathBuf,
}

pub enum Behaviour<'a> {
    /// Writes the file of that extension, holding these bytes.
    Makes(&'a str, &'a [u8]),
    /// Says this on its error output and exits with 1.
    Fails(&'a str),
    /// Exits 0 having written nothing.
    Nothing,
    /// Waits for a long time.
    Hangs,
}

pub fn fake_nsz(dir: &Path, behaviour: &Behaviour<'_>) -> FakeNsz {
    let program = dir.join("fake-nsz");
    let calls = dir.join("nsz-calls");
    let produced = dir.join("nsz-produced");
    let action = match behaviour {
        Behaviour::Makes(extension, bytes) => {
            fs::write(&produced, bytes).expect("write what nsz makes");
            format!(
                "stem=\"${{file##*/}}\"; stem=\"${{stem%.*}}\"; /bin/cat {} > \"$out/$stem.{extension}\"",
                produced.display()
            )
        }
        Behaviour::Fails(said) => format!("printf '%s\\n' '{said}' >&2; exit 1"),
        Behaviour::Nothing => ":".to_owned(),
        Behaviour::Hangs => "exec /bin/sleep 600".to_owned(),
    };
    emukeep_testkit::write_executable(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {calls}\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    -o) out=\"$2\"; shift ;;\n    --keys) shift ;;\n    -D) ;;\n    *) file=\"$1\" ;;\n  esac\n  shift\ndone\n{action}\n",
            calls = calls.display()
        ),
    );
    FakeNsz { program, calls }
}

impl FakeNsz {
    /// The argument lines of every call.
    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(&self.calls)
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub fn options(&self) -> Options {
        Options {
            keep_old_updates: false,
            nsz: Ok(self.program.clone()),
        }
    }
}
