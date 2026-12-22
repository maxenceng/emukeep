//! The cache of enumerated pads, under `$XDG_CACHE_HOME/emukeep` (else `~/.cache/emukeep`).
//!
//! Enumerating loads SDL and starts it, and for a Flatpak starts a sandbox, so the result is kept
//! for as long as nothing it depends on changed. An entry is for one library and holds the key
//! it was made under: the connected input devices, the library's path and modification time, and
//! the hints and environment. The same library with another key replaces the entry. A cache that
//! is missing, cannot be read, is not what emukeep wrote or holds pads it cannot read is no
//! cache: the pads are enumerated again, and a cache that cannot be written is only a missed
//! chance, so neither ever fails a command.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use super::ConnectedPad;
use super::wire;
use crate::adapters::Host;
use crate::json;
use crate::json_read::{self, Json};

/// Where the cache is: `$XDG_CACHE_HOME/emukeep` when that is absolute, else `~/.cache/emukeep`.
pub fn cache_dir(host: &Host) -> PathBuf {
    host.absolute_env("XDG_CACHE_HOME")
        .unwrap_or_else(|| host.home.join(".cache"))
        .join("emukeep")
}

/// What an entry is for: the library it was enumerated with, and everything the result depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheKey {
    /// Names the entry: one library has one.
    slot: String,
    /// What the entry must have been made under to be used.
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

/// A folder of cache entries.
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

    /// The pads kept for `key`, when there are some for exactly that key.
    pub fn load(&self, key: &CacheKey) -> Option<Vec<ConnectedPad>> {
        let text = fs::read_to_string(self.file(key)).ok()?;
        let root = json_read::parse(&text).ok()?;
        let same = |name: &str, wanted: &str| root.get(name).and_then(Json::as_str) == Some(wanted);
        if !same("slot", &key.slot) || !same("key", &key.text) {
            return None;
        }
        wire::read_pads(&root).ok()
    }

    /// Keeps `pads` for `key`, replacing what the library's entry held. The entry is written
    /// beside itself and moved into place, so a reader never sees half of it.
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

/// A hash that is the same on every build, which `DefaultHasher` does not promise.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests;
