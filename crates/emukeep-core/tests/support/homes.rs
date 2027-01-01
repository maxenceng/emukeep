use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{Adapter, AdapterError, AdapterRegistry, stage_entries};
use emukeep_core::intent::{self, NativeEntry, NativeKey, Place, Scope, Setting, Value};

pub struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    pub fn from_fixture(name: &str) -> Self {
        let source = super::fixtures().join("homes").join(name).join("home");
        let dir = tempfile::tempdir().expect("temp dir");
        copy_tree(&source, dir.path());
        Self { dir }
    }

    pub fn empty() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temp dir"),
        }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn read(&self, relative: &str) -> String {
        super::read(&self.dir.path().join(relative))
    }

    pub fn deploy_flatpak(&self, app_id: &str, branch: &str, commit: &str, metadata: &str) {
        let app = self.path().join(".local/share/flatpak/app").join(app_id);
        let moved = app.join("x86_64").join(branch);
        fs::create_dir_all(&moved).expect("create the branch");
        fs::rename(app.join("current/active"), moved.join(commit)).expect("move the deployment");
        fs::remove_dir(app.join("current")).expect("remove the plain current");
        fs::write(moved.join(commit).join("metadata"), metadata).expect("write the metadata");
        std::os::unix::fs::symlink(commit, moved.join("active")).expect("link active");
        std::os::unix::fs::symlink(Path::new("x86_64").join(branch), app.join("current"))
            .expect("link current");
    }
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).expect("read a fixture home") {
        let entry = entry.expect("read a fixture home entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            fs::create_dir_all(&target).expect("create a dir in the home");
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy a fixture file");
        }
    }
}

pub fn adapter_for(name: &str, emulator_toml: &str, home: &Path) -> Box<dyn Adapter> {
    let intent_dir = tempfile::tempdir().expect("temp dir");
    let file: PathBuf = intent_dir
        .path()
        .join("emulators")
        .join(format!("{name}.toml"));
    fs::create_dir_all(file.parent().expect("a parent")).expect("create emulators/");
    fs::write(&file, emulator_toml).expect("write the emulator file");
    let registry = AdapterRegistry::new(home);
    let loaded = intent::load(intent_dir.path(), &registry).unwrap_or_else(|problems| {
        let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
        panic!("the intent is refused: {lines:?}");
    });
    registry
        .adapter(name, &loaded.targets()[name])
        .expect("the registry has an adapter for the target")
}

pub fn apply(adapter: &dyn Adapter, entries: &[NativeEntry]) -> Result<Vec<PathBuf>, AdapterError> {
    let staged = stage_entries(adapter, &adapter.installs()[0], entries)?;
    for file in &staged {
        file.save()?;
    }
    Ok(staged.into_iter().map(|file| file.path).collect())
}

pub fn set(target: &str, key: &NativeKey, value: Value) -> NativeEntry {
    entry(target, key, Setting::Set(value))
}

pub fn unset(target: &str, key: &NativeKey) -> NativeEntry {
    entry(target, key, Setting::Unset)
}

fn entry(target: &str, key: &NativeKey, setting: Setting) -> NativeEntry {
    NativeEntry {
        target: target.to_owned(),
        scope: Scope::Global,
        key: key.clone(),
        setting,
        at: Place {
            file: PathBuf::from("emulators").join(format!("{target}.toml")),
            line: 1,
        },
    }
}

pub fn changed_lines(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let before: Vec<&str> = before.split('\n').collect();
    let after: Vec<&str> = after.split('\n').collect();
    let head = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let tail = before[head..]
        .iter()
        .rev()
        .zip(after[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let own = |lines: &[&str]| lines.iter().map(|l| (*l).to_owned()).collect();
    (
        own(&before[head..before.len() - tail]),
        own(&after[head..after.len() - tail]),
    )
}
