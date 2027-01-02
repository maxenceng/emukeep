use std::path::{Path, PathBuf};

use super::AdapterError;
use crate::adapters::codec::Codec;
use crate::adapters::content::PlacedFolder;
use crate::intent::{Enabling, NativeEntry, NativeKey, Setting, Value};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mirrored {
    pub entries: Vec<NativeEntry>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unplugged {
    pub player: usize,
    pub system: String,
}

impl Unplugged {
    pub fn new(slot: usize, system: &str) -> Self {
        Self {
            player: slot + 1,
            system: system.to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedLayout {
    pub player: usize,
    pub system: String,
}

impl RemovedLayout {
    pub fn new(slot: usize, system: &str) -> Self {
        Self {
            player: slot + 1,
            system: system.to_owned(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pins(Vec<(NativeKey, Option<Value>)>);

impl Pins {
    pub fn of<'a>(entries: impl IntoIterator<Item = &'a NativeEntry>) -> Self {
        Self(
            entries
                .into_iter()
                .map(|entry| {
                    let value = match &entry.setting {
                        Setting::Set(value) => Some(value.clone()),
                        Setting::Unset => None,
                    };
                    (entry.key.clone(), value)
                })
                .collect(),
        )
    }

    pub fn get(&self, file: &str, section: &str, key: &str) -> Option<Option<&Value>> {
        self.0
            .iter()
            .find(|(named, _)| {
                named.file == file
                    && named
                        .section
                        .as_deref()
                        .is_some_and(|named| named.eq_ignore_ascii_case(section))
                    && named.key.eq_ignore_ascii_case(key)
            })
            .map(|(_, value)| value.as_ref())
    }

    pub fn has(&self, file: &str, section: &str, key: &str) -> bool {
        self.get(file, section, key).is_some()
    }
}

pub struct OpenFile {
    pub path: PathBuf,
    pub original: String,
    pub codec: Box<dyn Codec>,
}

impl OpenFile {
    pub fn changed(&self) -> bool {
        self.codec.render() != self.original
    }
}

pub struct GameFiles {
    pub settings: Vec<OpenFile>,
    pub beside: Vec<OpenFile>,
    pub sources: Vec<(PathBuf, PathBuf)>,
    pub folders: Vec<PlacedFolder>,
    pub held: Vec<PlacedFolder>,
    pub enabled: Vec<Enabling>,
    pub pins: Pins,
    pub own_pins: Pins,
    pub unplugged: Vec<Unplugged>,
    pub warnings: Vec<String>,
}

impl GameFiles {
    pub fn new(settings: OpenFile) -> Self {
        Self::of(vec![settings])
    }

    pub fn of(settings: Vec<OpenFile>) -> Self {
        Self {
            settings,
            beside: Vec::new(),
            sources: Vec::new(),
            folders: Vec::new(),
            held: Vec::new(),
            enabled: Vec::new(),
            pins: Pins::default(),
            own_pins: Pins::default(),
            unplugged: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn settings_file(&self) -> Result<&OpenFile, AdapterError> {
        match self.settings.as_slice() {
            [file] => Ok(file),
            other => Err(AdapterError::SettingsFiles { count: other.len() }),
        }
    }

    pub fn settings_file_mut(&mut self) -> Result<&mut OpenFile, AdapterError> {
        let count = self.settings.len();
        match self.settings.as_mut_slice() {
            [file] => Ok(file),
            _ => Err(AdapterError::SettingsFiles { count }),
        }
    }

    pub fn changed(&self) -> impl Iterator<Item = &OpenFile> {
        self.settings
            .iter()
            .chain(&self.beside)
            .filter(|file| file.changed())
    }
}

pub struct GlobalFiles {
    pub own: Vec<OpenFile>,
    pub folders: Vec<PlacedFolder>,
    pub held: Vec<PlacedFolder>,
    pub enabled: Vec<Enabling>,
    pub pins: Pins,
    pub unplugged: Vec<Unplugged>,
    pub warnings: Vec<String>,
}

impl GlobalFiles {
    pub fn new(own: Vec<OpenFile>) -> Self {
        Self {
            own,
            folders: Vec::new(),
            held: Vec::new(),
            enabled: Vec::new(),
            pins: Pins::default(),
            unplugged: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Run<'a> {
    pub entries: &'a [NativeEntry],
    pub own: &'a [OpenFile],
    pub games: &'a [(String, GameFiles)],
}

impl<'a> Run<'a> {
    pub fn empty() -> Self {
        Self {
            entries: &[],
            own: &[],
            games: &[],
        }
    }

    pub fn staged(&self, path: &Path) -> Option<&'a str> {
        self.own
            .iter()
            .chain(
                self.games
                    .iter()
                    .flat_map(|(_, files)| files.settings.iter().chain(&files.beside)),
            )
            .rfind(|file| file.path == path)
            .map(|file| file.codec.render())
    }

    pub fn text(&self, path: &Path) -> String {
        self.staged(path).map_or_else(
            || {
                std::fs::read(path)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default()
            },
            str::to_owned,
        )
    }
}
