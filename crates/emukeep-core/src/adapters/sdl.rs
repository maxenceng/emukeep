//! Which SDL an install reads input through, for `pads` to enumerate the pads as the emulator
//! sees them.
//!
//! An adapter answers [`Adapter::sdl_source`](super::Adapter::sdl_source) from its version tables
//! (the SDL major version and the hints, [`SdlTable`]) and from what the install ships: a copy of
//! libSDL3 beside the executable or, for a Flatpak, somewhere in its `/app`. What an AppImage
//! holds is not looked at: it is a squashfs that cannot be loaded from without unpacking it, and
//! a library unpacked to a scratch folder has a new path each time.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::version::SdlTable;

/// How far below an install's folder a copy of libSDL3 is looked for.
const FLATPAK_DEPTH: usize = 4;

/// Where a Flatpak's `/app` is on the host and in its sandbox.
const SANDBOX_APP: &str = "/app";

/// The SDL one install of an emulator reads input through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdlSource {
    /// The SDL major version the emulator reads input through, 2 or 3. A pad enumerated with SDL3
    /// for an emulator that reads SDL2 may carry an id the emulator writes differently.
    pub major: u8,
    /// The copies of libSDL3 the install ships, as paths on the host, in the order to try them.
    pub bundled: Vec<PathBuf>,
    /// The sandbox of a Flatpak that ships a copy of libSDL3, which is where that copy was built
    /// to run.
    pub sandbox: Option<SandboxSource>,
    /// The hints the emulator sets before SDL starts, as `(name, value)`.
    pub hints: Vec<(String, String)>,
}

/// A Flatpak that ships libSDL3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSource {
    pub app_id: String,
    /// The copies of libSDL3 as the sandbox sees them (`/app/lib/libSDL3.so.0`).
    pub libraries: Vec<PathBuf>,
}

/// What an install ships, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shipped {
    /// Nothing that can be looked in: an AppImage, or an install whose files are not known.
    Nothing,
    /// The folder the executable is in.
    Folder(PathBuf),
    /// The `files` dir of a Flatpak's active deployment, which is its `/app`.
    Flatpak { app_id: String, files: PathBuf },
}

impl SdlSource {
    /// The source of an install that ships `shipped`, reading input as `table` says.
    pub fn new(table: &SdlTable, shipped: &Shipped) -> Self {
        let (bundled, sandbox) = match shipped {
            Shipped::Nothing => (Vec::new(), None),
            Shipped::Folder(folder) => (libraries_in(folder, 1), None),
            Shipped::Flatpak { app_id, files } => {
                let bundled = libraries_in(files, FLATPAK_DEPTH);
                let libraries: Vec<PathBuf> = bundled
                    .iter()
                    .filter_map(|path| path.strip_prefix(files).ok())
                    .map(|relative| Path::new(SANDBOX_APP).join(relative))
                    .collect();
                let sandbox = (!libraries.is_empty()).then(|| SandboxSource {
                    app_id: app_id.clone(),
                    libraries,
                });
                (bundled, sandbox)
            }
        };
        Self {
            major: table.major,
            bundled,
            sandbox,
            hints: table.hints.clone(),
        }
    }
}

/// Whether `name` is libSDL3 itself (`libSDL3.so`, `libSDL3.so.0`, `libSDL3.so.0.4.22`) and not a
/// library named after it (`libSDL3_image.so`).
fn is_libsdl3(name: &str) -> bool {
    match name.strip_prefix("libSDL3.so") {
        Some("") => true,
        Some(rest) => rest.strip_prefix('.').is_some_and(|version| {
            !version.is_empty()
                && version
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        }),
        None => false,
    }
}

/// The copies of libSDL3 in `root` and, to `depth` levels, below it: a file or a link to one,
/// shallowest first and by name.
fn libraries_in(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = vec![root.to_owned()];
    for _ in 0..depth {
        let mut next = Vec::new();
        let mut here = Vec::new();
        for dir in &level {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
                let name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
                if path.is_dir() {
                    next.push(path);
                } else if is_libsdl3(name) && path.is_file() {
                    here.push(path);
                }
            }
        }
        here.sort();
        found.extend(here);
        level = next;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_libsdl3_itself_is_a_copy() {
        for name in ["libSDL3.so", "libSDL3.so.0", "libSDL3.so.0.4.22"] {
            assert!(is_libsdl3(name), "{name}");
        }
        for name in [
            "libSDL3_image.so",
            "libSDL3.so.",
            "libSDL3.so.x",
            "libSDL3.so.0.",
            "libSDL3.a",
            "libSDL2-2.0.so.0",
            "libSDL3",
        ] {
            assert!(!is_libsdl3(name), "{name}");
        }
    }
}
