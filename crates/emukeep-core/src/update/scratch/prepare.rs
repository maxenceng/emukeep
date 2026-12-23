//! Making the scratch copy: every config copied with the paths it names pointed at the copy, the
//! intent staged in it, the first-run keys seeded, the folders made and the user's keys linked.

use std::fs;
use std::path::{Path, PathBuf};

use super::Layout;
use crate::adapters::codec::Codec;
use crate::adapters::{Adapter, Install, ProbeRecipe, ProbedEntry, StagedConfig, StagedProbe};
use crate::intent::Value;

/// One settings file of the scratch, as it was handed to the build.
pub struct Copy {
    /// The user's file the copy is of.
    pub real: PathBuf,
    pub scratch: PathBuf,
    pub file: String,
    pub game: Option<String>,
    /// The file as the build was given it, read the way the build's save is read back.
    pub given: Box<dyn Codec>,
    /// The bytes and the stamp of the copy as it was written, to tell whether the build saved it.
    given_bytes: Vec<u8>,
    stamp: Stamp,
}

/// What changes when a file is written: its time, its inode (a save renamed into place) and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: Option<std::time::SystemTime>,
    inode: u64,
    len: u64,
}

impl Stamp {
    fn of(path: &Path) -> std::io::Result<Self> {
        use std::os::unix::fs::MetadataExt as _;
        let meta = fs::metadata(path)?;
        Ok(Self {
            modified: meta.modified().ok(),
            inode: meta.ino(),
            len: meta.len(),
        })
    }
}

impl Copy {
    /// Whether the build left the copy as it was given: the same bytes, never written again. A
    /// copy that cannot be read is not said to be untouched; reading it back says why.
    pub fn untouched(&self) -> bool {
        Stamp::of(&self.scratch).is_ok_and(|now| now == self.stamp)
            && fs::read(&self.scratch).is_ok_and(|now| now == self.given_bytes)
    }
}

/// What the build is started on.
pub struct Prepared {
    pub copies: Vec<Copy>,
    /// The entries to judge: those the probe does not set itself.
    pub entries: Vec<ProbedEntry>,
    /// What the probe sets itself, which the intent also names: not judged.
    pub masked: Vec<String>,
    /// The scratch folders to watch for a write.
    pub watched: Vec<PathBuf>,
    /// The user's folders linked into the scratch, which the probe must leave as they are.
    pub linked: Vec<PathBuf>,
}

/// Copies `install`'s files into the scratch `layout`, staged with the intent (`staged`), seeded
/// and linked as `recipe` says. The reason the probe cannot tell, when a link's source is missing
/// or empty, or a file cannot be written or read.
pub fn prepare(
    adapter: &dyn Adapter,
    install: &Install,
    recipe: &ProbeRecipe,
    mut staged: StagedProbe,
    layout: &Layout,
) -> Result<Prepared, String> {
    for link in &recipe.link {
        let empty = fs::read_dir(&link.from).map_or(true, |mut entries| entries.next().is_none());
        if empty {
            return Err(format!(
                "{} is missing or empty: the build asks for it on every start and waits for an answer",
                link.from.display()
            ));
        }
    }
    // The first-run keys, in the files the entries stage or in the files they are in.
    let mut masked = Vec::new();
    for (key, value) in &recipe.seed {
        let at = match staged
            .files
            .iter()
            .position(|file| file.game.is_none() && file.file == key.file)
        {
            Some(at) => at,
            None => {
                let open = adapter
                    .open(install, &key.file)
                    .map_err(|err| format!("{} cannot be seeded: {err}", key.file))?;
                staged.files.push(StagedConfig {
                    open,
                    file: key.file.clone(),
                    game: None,
                });
                staged.files.len() - 1
            }
        };
        staged.files[at]
            .open
            .codec
            .set(key, value)
            .map_err(|err| format!("{key} cannot be seeded: {err}"))?;
        staged.entries.retain(|probed| {
            let same = probed.game.is_none()
                && probed.file == key.file
                && probed.written_key.section == key.section
                && probed.written_key.key == key.key;
            if same {
                masked.push(format!(
                    "{} is set by the probe itself ({}), so the intent's entry is not judged",
                    probed.entry.key,
                    seed_text(value)
                ));
            }
            !same
        });
    }
    // The configs nothing stages, copied as they are.
    let staged_paths: Vec<&Path> = staged.files.iter().map(|f| f.open.path.as_path()).collect();
    for real in install.files.values() {
        if !staged_paths.contains(&real.as_path()) {
            copy_raw(real, &layout.of(real), layout)?;
        }
    }
    let mut watched = Vec::new();
    let mut copies = Vec::new();
    for config in staged.files {
        let scratch = layout.of(&config.open.path);
        let text = layout.rewrite(config.open.codec.render());
        write(&scratch, text.as_bytes())?;
        let stamp = Stamp::of(&scratch).map_err(|err| format!("{}: {err}", scratch.display()))?;
        let given = config
            .open
            .codec
            .reopen(&text)
            .map_err(|err| format!("{} cannot be read back: {err}", scratch.display()))?;
        copies.push(Copy {
            real: config.open.path,
            scratch,
            file: config.file,
            game: config.game,
            given,
            given_bytes: text.into_bytes(),
            stamp,
        });
    }
    // What counts as the build saving: a write to one of its config files, the ones it is given,
    // and not to a log or a cache beside them.
    for path in install.files.values().map(|real| layout.of(real)).chain(
        copies
            .iter()
            .filter(|c| c.game.is_none())
            .map(|c| c.scratch.clone()),
    ) {
        if !watched.contains(&path) {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
            }
            watched.push(path);
        }
    }
    for folder in &recipe.folders {
        let made = layout.of(folder);
        fs::create_dir_all(&made).map_err(|err| format!("{}: {err}", made.display()))?;
    }
    let mut linked = Vec::new();
    for link in &recipe.link {
        let at = layout.of(&link.from);
        fs::create_dir_all(&at).map_err(|err| format!("{}: {err}", at.display()))?;
        let entries =
            fs::read_dir(&link.from).map_err(|err| format!("{}: {err}", link.from.display()))?;
        for entry in entries {
            let entry = entry.map_err(|err| format!("{}: {err}", link.from.display()))?;
            let name = entry.file_name();
            let generated = name.to_str().is_some_and(|name| {
                link.generated
                    .iter()
                    .any(|end| name.ends_with(end.as_str()))
            });
            if generated {
                continue;
            }
            std::os::unix::fs::symlink(entry.path(), at.join(&name))
                .map_err(|err| format!("{}: {err}", at.join(&name).display()))?;
        }
        linked.push(link.from.clone());
    }
    Ok(Prepared {
        copies,
        entries: staged.entries,
        masked,
        watched,
        linked,
    })
}

impl Prepared {
    /// What to say of each copy holding an entry that the build did not save: its entries are
    /// judged as it was given. A build saves only what it loaded (RetroArch with no core writes no
    /// options file), so such a copy does not make the probe inconclusive, but the report says so.
    pub fn unsaved(&self) -> Vec<String> {
        self.copies
            .iter()
            .filter(|copy| {
                self.entries
                    .iter()
                    .any(|entry| entry.file == copy.file && entry.game == copy.game)
            })
            .filter(|copy| copy.untouched())
            .map(|copy| {
                let of = copy
                    .game
                    .as_ref()
                    .map_or(String::new(), |game| format!(" of game {game}"));
                format!(
                    "{}{of} was not saved by the build: its entries are judged as it was given",
                    copy.file
                )
            })
            .collect()
    }
}

fn seed_text(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        Value::Integer(n) => n.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Boolean(b) => b.to_string(),
    }
}

/// Copies `real` to `to` when it is there, pointing the paths a text file names at the copy.
fn copy_raw(real: &Path, to: &Path, layout: &Layout) -> Result<(), String> {
    let bytes = match fs::read(real) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("{} cannot be read: {err}", real.display())),
    };
    match String::from_utf8(bytes) {
        Ok(text) => write(to, layout.rewrite(&text).as_bytes()),
        Err(not_text) => write(to, not_text.as_bytes()),
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|err| format!("{}: {err}", path.display()))
}
