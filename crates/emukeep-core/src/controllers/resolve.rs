use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::cache::{Cache, CacheKey};
use super::devices;
use super::{ConnectedPad, EnumerateError, Library, PadEnumerator, Setup};
use crate::adapters::SdlSource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tried {
    pub library: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Used {
    Own(PathBuf),
    InSandbox {
        app_id: String,
    },
    Host {
        library: PathBuf,
        own_failed: Vec<Tried>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enumeration {
    pub pads: Vec<ConnectedPad>,
    pub library: Used,
    pub emulator_sdl_major: u8,
    pub cached: bool,
}

impl Enumeration {
    pub fn is_host_copy(&self) -> bool {
        matches!(self.library, Used::Host { .. })
    }

    pub fn is_sdl3_for_sdl2_emulator(&self) -> bool {
        self.emulator_sdl_major == 2
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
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

const SYSTEM_NAMES: [&str; 2] = ["libSDL3.so.0", "libSDL3.so"];

pub fn system_libraries(dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter()
        .flat_map(|dir| SYSTEM_NAMES.map(|name| dir.join(name)))
        .filter(|path| path.is_file())
        .collect()
}

pub struct Resolver<'a> {
    enumerator: &'a dyn PadEnumerator,
    system: Vec<PathBuf>,
    cache: Option<(Cache, PathBuf)>,
}

impl<'a> Resolver<'a> {
    pub fn new(enumerator: &'a dyn PadEnumerator, system: Vec<PathBuf>) -> Self {
        Self {
            enumerator,
            system,
            cache: None,
        }
    }

    #[must_use]
    pub fn with_cache(self, cache: Cache, sys: PathBuf) -> Self {
        Self {
            cache: Some((cache, sys)),
            ..self
        }
    }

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
