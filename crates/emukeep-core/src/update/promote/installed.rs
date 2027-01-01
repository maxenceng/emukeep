use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::flat_toml;
use super::store::Store;

pub const UNKNOWN: &str = "unknown";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledBuild {
    pub version: String,
    pub tag: Option<String>,
    pub sha256: Option<String>,
    pub commit: Option<String>,
    pub source: String,
    pub date: String,
}

impl InstalledBuild {
    pub fn label(&self) -> &str {
        match (&self.tag, self.version.as_str()) {
            (Some(tag), UNKNOWN) => tag,
            (_, version) => version,
        }
    }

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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    builds: BTreeMap<String, InstalledBuild>,
}

impl Installed {
    pub fn read(store: &Store) -> Result<Self, String> {
        Self::read_at(&store.installed())
    }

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

    pub fn write(&self, store: &Store) -> Result<(), String> {
        self.write_at(&store.installed())
    }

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
