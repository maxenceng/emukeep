//! Choosing the copy of libSDL3 to enumerate with, and keeping what it listed.
//!
//! An emulator sees the pads through its own SDL, with its own hints, so its own copy is the one
//! to ask. In order: each copy its install ships, loaded on the host; for a Flatpak whose copy
//! does not load there, the same copy run inside its sandbox; then the host's own libSDL3, whose
//! answer is flagged because it may differ from what the emulator sees. When none loads the
//! command is refused, naming every path tried.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::cache::{Cache, CacheKey};
use super::devices;
use super::{ConnectedPad, EnumerateError, Library, PadEnumerator, Setup};
use crate::adapters::SdlSource;

/// A copy of libSDL3 that did not give an answer, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tried {
    /// The path, or for a Flatpak's sandbox its app id.
    pub library: String,
    pub reason: String,
}

/// Which copy of libSDL3 listed the pads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Used {
    /// The copy the emulator's install ships, loaded on the host.
    Own(PathBuf),
    /// The copy a Flatpak ships, run inside its sandbox because it does not load on the host.
    InSandbox { app_id: String },
    /// The host's own libSDL3, because the emulator's copy gave no answer: the pads may not be
    /// what the emulator sees. `own_failed` is what was tried before, and why each failed.
    Host {
        library: PathBuf,
        own_failed: Vec<Tried>,
    },
}

/// The pads connected, as one copy of SDL listed them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enumeration {
    pub pads: Vec<ConnectedPad>,
    pub library: Used,
    /// The SDL major version the emulator reads input through. An emulator on SDL2 is enumerated
    /// with SDL3 all the same, so the ids it writes may not be the ones SDL3 gives.
    pub emulator_sdl_major: u8,
    /// Whether the pads were read from the cache and SDL was not started.
    pub cached: bool,
}

impl Enumeration {
    /// Whether the host's copy of libSDL3 answered, and not the emulator's own.
    pub fn is_host_copy(&self) -> bool {
        matches!(self.library, Used::Host { .. })
    }

    /// Whether the emulator reads input through SDL2 and the pads were listed by SDL3, so a
    /// caller can refuse to vouch for an exact id.
    pub fn is_sdl3_for_sdl2_emulator(&self) -> bool {
        self.emulator_sdl_major == 2
    }
}

/// Why pads cannot be enumerated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// No copy of libSDL3 gave an answer.
    NoLibrary { tried: Vec<Tried> },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::NoLibrary { tried } = self;
        f.write_str("no copy of libSDL3 gave an answer; tried")?;
        for (i, one) in tried.iter().enumerate() {
            write!(
                f,
                "{} {}: {}",
                if i == 0 { "" } else { ";" },
                one.library,
                one.reason
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for Refused {}

/// Where the host keeps its libSDL3, by name, as the dynamic loader's search would have it.
const SYSTEM_NAMES: [&str; 2] = ["libSDL3.so.0", "libSDL3.so"];

/// The files in `dirs` that are the host's libSDL3, in the order of `dirs`.
pub fn system_libraries(dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter()
        .flat_map(|dir| SYSTEM_NAMES.map(|name| dir.join(name)))
        .filter(|path| path.is_file())
        .collect()
}

/// Enumerates pads with the copy of libSDL3 an install calls for.
pub struct Resolver<'a> {
    enumerator: &'a dyn PadEnumerator,
    system: Vec<PathBuf>,
    cache: Option<(Cache, PathBuf)>,
}

impl<'a> Resolver<'a> {
    /// A resolver that asks `enumerator`, with `system` as the files that are the host's libSDL3,
    /// in order. After them the dynamic loader is asked for `libSDL3.so.0` and `libSDL3.so` by
    /// name, which finds a copy in a place `system` does not list.
    pub fn new(enumerator: &'a dyn PadEnumerator, system: Vec<PathBuf>) -> Self {
        Self {
            enumerator,
            system,
            cache: None,
        }
    }

    /// The same resolver, keeping what it enumerates in `cache`, which is keyed by the input
    /// devices listed under `sys` (`/sys`).
    #[must_use]
    pub fn with_cache(self, cache: Cache, sys: PathBuf) -> Self {
        Self {
            cache: Some((cache, sys)),
            ..self
        }
    }

    /// The pads `source`'s install sees, with `setup`.
    pub fn enumerate(&self, source: &SdlSource, setup: &Setup) -> Result<Enumeration, Refused> {
        let devices = self
            .cache
            .as_ref()
            .and_then(|(_, sys)| devices::fingerprint(sys));
        let mut own_failed = Vec::new();
        let finished = |pads, cached, library| Enumeration {
            pads,
            library,
            emulator_sdl_major: source.major,
            cached,
        };

        for path in &source.bundled {
            let library = Library::File(path.clone());
            match self.attempt(&library, &stamp(&source.bundled), setup, devices.as_deref()) {
                Ok((pads, cached)) => return Ok(finished(pads, cached, Used::Own(path.clone()))),
                Err(err) => own_failed.push(tried(&library, &err)),
            }
        }
        if let Some(sandbox) = &source.sandbox {
            let library = Library::Sandbox {
                app_id: sandbox.app_id.clone(),
                libraries: sandbox.libraries.clone(),
            };
            match self.attempt(&library, &stamp(&source.bundled), setup, devices.as_deref()) {
                Ok((pads, cached)) => {
                    let used = Used::InSandbox {
                        app_id: sandbox.app_id.clone(),
                    };
                    return Ok(finished(pads, cached, used));
                }
                Err(err) => own_failed.push(tried(&library, &err)),
            }
        }
        let mut tried_here = own_failed.clone();
        let by_name = SYSTEM_NAMES.map(PathBuf::from);
        for path in self.system.iter().chain(&by_name) {
            let library = Library::File(path.clone());
            match self.attempt(
                &library,
                &stamp(std::slice::from_ref(path)),
                setup,
                devices.as_deref(),
            ) {
                Ok((pads, cached)) => {
                    let used = Used::Host {
                        library: path.clone(),
                        own_failed,
                    };
                    return Ok(finished(pads, cached, used));
                }
                Err(err) => tried_here.push(tried(&library, &err)),
            }
        }
        Err(Refused::NoLibrary { tried: tried_here })
    }

    /// The pads `library` lists: from the cache when it holds them for the same key, else from
    /// SDL, which is then kept. `stamped` names the files whose change makes the library another.
    fn attempt(
        &self,
        library: &Library,
        stamped: &str,
        setup: &Setup,
        devices: Option<&str>,
    ) -> Result<(Vec<ConnectedPad>, bool), EnumerateError> {
        let key = devices.map(|devices| {
            CacheKey::new(
                slot(library),
                format!(
                    "wire: 2\ndevices:\n{devices}\nlibrary: {}\n{stamped}\n{}",
                    slot(library),
                    setup.fingerprint()
                ),
            )
        });
        if let (Some((cache, _)), Some(key)) = (&self.cache, &key)
            && let Some(pads) = cache.load(key)
        {
            return Ok((pads, true));
        }
        let pads = self.enumerator.enumerate(library, setup)?;
        if let (Some((cache, _)), Some(key)) = (&self.cache, &key) {
            // A cache that cannot be written only costs the next run an enumeration.
            let _ = cache.store(key, &pads);
        }
        Ok((pads, false))
    }
}

fn slot(library: &Library) -> String {
    match library {
        Library::File(path) => path.display().to_string(),
        Library::Sandbox { app_id, .. } => format!("flatpak:{app_id}"),
    }
}

fn tried(library: &Library, err: &EnumerateError) -> Tried {
    Tried {
        library: match library {
            Library::File(path) => path.display().to_string(),
            Library::Sandbox { app_id, .. } => format!("{app_id}'s sandbox"),
        },
        reason: err.message.clone(),
    }
}

/// The path and modification time of each file, which tell a library that was replaced from the
/// one a cache entry was made with.
fn stamp(files: &[PathBuf]) -> String {
    let one = |path: &Path| {
        let modified = fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or_else(
                || "unknown".to_owned(),
                |since| format!("{}.{:09}", since.as_secs(), since.subsec_nanos()),
            );
        format!("{}@{modified}", path.display())
    };
    files
        .iter()
        .map(|path| one(path))
        .collect::<Vec<_>>()
        .join("\n")
}
