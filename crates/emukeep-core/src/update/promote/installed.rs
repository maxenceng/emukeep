//! `installed.toml`: the build each emulator has, as emukeep last installed or first found it.
//! A rolling tag or a Flatpak cannot be told apart from its file, so the record is what says
//! which build is there.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::flat_toml;
use super::store::Store;

/// What `unknown` builds say they are.
pub const UNKNOWN: &str = "unknown";

/// One emulator's build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledBuild {
    /// Its version as the adapter's scheme writes it (what a config backup is labelled with), or
    /// [`UNKNOWN`] when it cannot be read or the build was installed before emukeep.
    pub version: String,
    /// The tag of the release it came from, when it came from one.
    pub tag: Option<String>,
    /// The sha256 of a program build's file.
    pub sha256: Option<String>,
    /// The commit of a Flatpak.
    pub commit: Option<String>,
    /// Where it is from and how it was verified.
    pub source: String,
    /// When it was recorded, in UTC (`2026-12-24T10:00:00Z`).
    pub date: String,
}

impl InstalledBuild {
    /// How a person is told which build it is: its version, else its release's tag.
    pub fn label(&self) -> &str {
        match (&self.tag, self.version.as_str()) {
            (Some(tag), UNKNOWN) => tag,
            (_, version) => version,
        }
    }

    /// A build that was there before emukeep installed one, known only by its hash or commit.
    pub fn unknown(sha256: Option<String>, commit: Option<String>, date: &str) -> Self {
        Self {
            version: UNKNOWN.to_owned(),
            tag: None,
            sha256,
            commit,
            source: "installed before emukeep".to_owned(),
            date: date.to_owned(),
        }
    }
}

/// Every emulator's build.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    builds: BTreeMap<String, InstalledBuild>,
}

impl Installed {
    /// The record in `store`: empty when there is none yet, an error when it cannot be read, so a
    /// record that is there is never written over unread.
    pub fn read(store: &Store) -> Result<Self, String> {
        Self::read_at(&store.installed())
    }

    /// The record at `path`, read as [`read`](Self::read) reads `installed.toml`.
    pub fn read_at(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(format!("{}: {err}", path.display())),
        };
        let tables = flat_toml::read(&text).map_err(|why| format!("{}: {why}", path.display()))?;
        let mut builds = BTreeMap::new();
        for (emulator, mut fields) in tables {
            let mut take = |field: &str| fields.remove(field);
            let (Some(version), Some(source), Some(date)) =
                (take("version"), take("source"), take("date"))
            else {
                return Err(format!(
                    "{}: [{emulator}] needs version, source and date",
                    path.display()
                ));
            };
            let build = InstalledBuild {
                version,
                tag: take("tag"),
                sha256: take("sha256"),
                commit: take("commit"),
                source,
                date,
            };
            builds.insert(emulator, build);
        }
        Ok(Self { builds })
    }

    pub fn get(&self, emulator: &str) -> Option<&InstalledBuild> {
        self.builds.get(emulator)
    }

    pub fn set(&mut self, emulator: &str, build: InstalledBuild) {
        self.builds.insert(emulator.to_owned(), build);
    }

    /// Writes the record into `store`, replacing the file in one rename.
    pub fn write(&self, store: &Store) -> Result<(), String> {
        self.write_at(&store.installed())
    }

    /// Writes the record at `path`, replacing the file in one rename.
    pub fn write_at(&self, path: &Path) -> Result<(), String> {
        let text = flat_toml::write(self.builds.iter().map(|(emulator, build)| {
            let mut fields = vec![("version", build.version.as_str())];
            if let Some(tag) = &build.tag {
                fields.push(("tag", tag.as_str()));
            }
            if let Some(sha256) = &build.sha256 {
                fields.push(("sha256", sha256.as_str()));
            }
            if let Some(commit) = &build.commit {
                fields.push(("commit", commit.as_str()));
            }
            fields.push(("source", build.source.as_str()));
            fields.push(("date", build.date.as_str()));
            (emulator.as_str(), fields)
        }));
        super::store::write_file(path, text.as_bytes())
    }
}
