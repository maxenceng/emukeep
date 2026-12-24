//! Config backups: the files `apply` may write for an emulator, copied before its promotion with
//! the version it had then. Each run has its folder, `backups/<run>/<emulator>`; only the newest
//! runs are kept, and the backup of a promotion is also copied into the rollback store, where it
//! stays until the next promotion of that emulator.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::flat_toml;
use super::store::Store;

const MANIFEST: &str = "manifest.toml";
const FILES: &str = "files";

/// One emulator's files, as one run found them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    dir: PathBuf,
    emulator: String,
    version: String,
    files: Vec<Saved>,
}

/// A file, and whether it was there.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Saved {
    path: PathBuf,
    present: bool,
}

impl Backup {
    /// Copies `files` of `emulator`, which has `version`, into the folder of `run`. A file that is
    /// not there is recorded as absent, and restoring removes it.
    pub fn take(
        store: &Store,
        run: &str,
        emulator: &str,
        version: &str,
        files: &[PathBuf],
    ) -> Result<Self, String> {
        let dir = store.backups().join(run).join(emulator);
        // A folder a killed run left is not mixed into this one.
        remove_tree(&dir)?;
        let copies = dir.join(FILES);
        fs::create_dir_all(&copies).map_err(|err| format!("{}: {err}", copies.display()))?;
        let mut saved = Vec::new();
        for (at, path) in files.iter().enumerate() {
            let present = match fs::copy(path, copies.join(at.to_string())) {
                Ok(_) => true,
                Err(err) if err.kind() == ErrorKind::NotFound => false,
                Err(err) => {
                    return Err(format!("{} could not be backed up: {err}", path.display()));
                }
            };
            saved.push(Saved {
                path: path.clone(),
                present,
            });
        }
        let backup = Self {
            dir,
            emulator: emulator.to_owned(),
            version: version.to_owned(),
            files: saved,
        };
        backup.write_manifest()?;
        Ok(backup)
    }

    /// The backup in `dir`.
    pub fn at(dir: &Path) -> Result<Self, String> {
        let manifest = dir.join(MANIFEST);
        let text = fs::read_to_string(&manifest)
            .map_err(|err| format!("{}: {err}", manifest.display()))?;
        let mut tables =
            flat_toml::read(&text).map_err(|why| format!("{}: {why}", manifest.display()))?;
        let head = tables
            .remove("backup")
            .ok_or_else(|| format!("{}: no [backup] table", manifest.display()))?;
        let field = |name: &str| {
            head.get(name)
                .cloned()
                .ok_or_else(|| format!("{}: [backup] has no {name}", manifest.display()))
        };
        let (emulator, version) = (field("emulator")?, field("version")?);
        let mut files = Vec::new();
        for at in 0.. {
            let Some(file) = tables.remove(&format!("file-{at}")) else {
                break;
            };
            let path = file
                .get("path")
                .ok_or_else(|| format!("{}: file-{at} has no path", manifest.display()))?;
            files.push(Saved {
                path: PathBuf::from(path),
                present: file.get("present").is_some_and(|present| present == "yes"),
            });
        }
        Ok(Self {
            dir: dir.to_owned(),
            emulator,
            version,
            files,
        })
    }

    /// The version the emulator had when the backup was taken.
    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn emulator(&self) -> &str {
        &self.emulator
    }

    /// Puts every file back as it was, and removes each one that was not there. Every file is
    /// tried; the reasons of those that could not be put back are joined.
    pub fn restore(&self) -> Result<(), String> {
        let mut problems = Vec::new();
        for (at, saved) in self.files.iter().enumerate() {
            let done = if saved.present {
                put_back(&self.dir.join(FILES).join(at.to_string()), &saved.path)
            } else {
                match fs::remove_file(&saved.path) {
                    Ok(()) => Ok(()),
                    Err(err) if crate::adapters::restore::absent(&err) => Ok(()),
                    Err(err) => Err(err.to_string()),
                }
            };
            if let Err(why) = done {
                problems.push(format!("{}: {why}", saved.path.display()));
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "the config backup could not be put back whole: {}",
                problems.join("; ")
            ))
        }
    }

    /// A copy of this backup at `<folder>/config`, replacing the one there.
    pub fn keep_in(&self, folder: &Path) -> Result<Self, String> {
        let to = folder.join("config");
        let part = folder.join("config.part");
        remove_tree(&part)?;
        copy_tree(&self.dir, &part)?;
        remove_tree(&to)?;
        fs::rename(&part, &to).map_err(|err| format!("{}: {err}", to.display()))?;
        Self::at(&to)
    }

    /// Deletes every run's backups but the newest `keep`.
    pub fn prune(store: &Store, keep: usize) -> Result<(), String> {
        let mut runs = runs(store)?;
        let old = runs.len().saturating_sub(keep);
        for run in runs.drain(..old) {
            remove_tree(&run)?;
        }
        Ok(())
    }

    /// The newest backup of `emulator` taken while it had `version`: among the runs kept, then the
    /// one in its rollback store.
    pub fn from_version(store: &Store, emulator: &str, version: &str) -> Option<Self> {
        let runs = runs(store).unwrap_or_default();
        runs.iter()
            .rev()
            .map(|run| run.join(emulator))
            .chain([store.rollback(emulator).join("config")])
            .filter(|dir| dir.join(MANIFEST).is_file())
            .filter_map(|dir| Self::at(&dir).ok())
            .find(|backup| backup.emulator == emulator && backup.version == version)
    }

    fn write_manifest(&self) -> Result<(), String> {
        let names: Vec<String> = (0..self.files.len())
            .map(|at| format!("file-{at}"))
            .collect();
        let paths: Vec<String> = self
            .files
            .iter()
            .map(|saved| saved.path.to_string_lossy().into_owned())
            .collect();
        let mut tables = vec![(
            "backup",
            vec![
                ("emulator", self.emulator.as_str()),
                ("version", self.version.as_str()),
            ],
        )];
        for ((name, path), saved) in names.iter().zip(&paths).zip(&self.files) {
            tables.push((
                name.as_str(),
                vec![
                    ("path", path.as_str()),
                    ("present", if saved.present { "yes" } else { "no" }),
                ],
            ));
        }
        let manifest = self.dir.join(MANIFEST);
        fs::write(&manifest, flat_toml::write(tables))
            .map_err(|err| format!("{}: {err}", manifest.display()))
    }
}

/// Each run's folder, oldest first: run names are UTC times, which sort as they happened.
fn runs(store: &Store) -> Result<Vec<PathBuf>, String> {
    let backups = store.backups();
    let entries = match fs::read_dir(&backups) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("{}: {err}", backups.display())),
    };
    let mut runs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    runs.sort();
    Ok(runs)
}

/// Writes the bytes of `copy` to `path` through a temporary file beside it. A config the user
/// linked elsewhere keeps its link: the bytes go to the file it points at, as `apply` writes them.
fn put_back(copy: &Path, path: &Path) -> Result<(), String> {
    let is_link = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    let resolved = if is_link {
        fs::canonicalize(path).ok()
    } else {
        None
    };
    let path = resolved.as_deref().unwrap_or(path);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|err| err.to_string())?;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.emukeep-restore"));
    fs::copy(copy, &temp)
        .and_then(|_| fs::rename(&temp, path))
        .map_err(|err| {
            let _ = fs::remove_file(&temp);
            err.to_string()
        })
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|err| format!("{}: {err}", to.display()))?;
    let entries = fs::read_dir(from).map_err(|err| format!("{}: {err}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("{}: {err}", from.display()))?;
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|err| format!("{}: {err}", path.display()))?;
        }
    }
    Ok(())
}

fn remove_tree(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}: {err}", dir.display())),
    }
}
