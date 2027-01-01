use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use super::ConnectedPad;
use super::wire;
use crate::adapters::Host;
use crate::json;
use crate::json_read::{self, Json};

pub fn cache_dir(host: &Host) -> PathBuf {
    host.absolute_env("XDG_CACHE_HOME")
        .unwrap_or_else(|| host.home.join(".cache"))
        .join("emukeep")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheKey {
    slot: String,
    text: String,
}

impl CacheKey {
    pub fn new(slot: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            slot: slot.into(),
            text: text.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn file(&self, key: &CacheKey) -> PathBuf {
        self.dir
            .join(format!("pads-{:016x}.json", fnv1a(&key.slot)))
    }

    pub fn load(&self, key: &CacheKey) -> Option<Vec<ConnectedPad>> {
        let text = fs::read_to_string(self.file(key)).ok()?;
        let root = json_read::parse(&text).ok()?;
        let same = |name: &str, wanted: &str| root.get(name).and_then(Json::as_str) == Some(wanted);
        if !same("slot", &key.slot) || !same("key", &key.text) {
            return None;
        }
        wire::read_pads(&root).ok()
    }

    pub fn store(&self, key: &CacheKey, pads: &[ConnectedPad]) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let file = self.file(key);
        let scratch = scratch_beside(&file);
        let text = format!(
            "{{\"slot\":{},\"key\":{},\"pads\":{}}}\n",
            json::string(&key.slot),
            json::string(&key.text),
            wire::pads_json(pads)
        );
        let written = fs::File::create(&scratch)
            .and_then(|mut out| out.write_all(text.as_bytes()))
            .and_then(|()| fs::rename(&scratch, &file));
        if written.is_err() {
            let _ = fs::remove_file(&scratch);
        }
        written
    }
}

fn scratch_beside(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    file.with_file_name(name)
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests;
