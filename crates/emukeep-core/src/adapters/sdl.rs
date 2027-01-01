use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::version::SdlTable;

const FLATPAK_DEPTH: usize = 4;

const SANDBOX_APP: &str = "/app";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdlSource {
    pub major: u8,
    pub bundled: Vec<PathBuf>,
    pub sandbox: Option<SandboxSource>,
    pub hints: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSource {
    pub app_id: String,
    pub libraries: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shipped {
    Nothing,
    Folder(PathBuf),
    Flatpak { app_id: String, files: PathBuf },
}

impl SdlSource {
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
