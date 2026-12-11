//! Reading a file inside an AppImage without starting what it holds.
//!
//! An AppImage is a runtime with a squashfs image appended, and the runtime itself answers
//! `--appimage-extract [pattern]`: it unpacks the matching files into `squashfs-root` under the
//! current folder and exits, whatever the app inside is. Every AppImage emulator needs this (its
//! version is in the metainfo it carries, and what it ships is in its files), so it lives here and
//! not in an adapter. A squashfs reader would be a heavy dependency, and asking the emulator's
//! own binary for its version would start the emulator.
//!
//! The runtime is a seam, [`AppImageRuntime`], so no test needs a real AppImage.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The folder the runtime unpacks into, under the folder it runs in.
const EXTRACTED: &str = "squashfs-root";

/// What unpacks an AppImage's files. A seam, so no test depends on a real AppImage.
pub trait AppImageRuntime: Send + Sync + fmt::Debug {
    /// Unpacks the files of `image` that match `pattern` into `EXTRACTED` under `into`, keeping
    /// their paths in the image. Files that match nothing are not an error.
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()>;
}

/// The AppImage's own runtime: the file itself, run with `--appimage-extract`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RunsImage;

impl AppImageRuntime for RunsImage {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        let status = Command::new(image)
            .arg("--appimage-extract")
            .arg(pattern)
            .current_dir(into)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "{} exited with {status} when asked to extract",
                image.display()
            )))
        }
    }
}

/// Files unpacked from an AppImage, in a scratch folder that is removed when this is dropped.
#[derive(Debug)]
pub struct Extracted {
    scratch: tempfile::TempDir,
}

impl Extracted {
    /// The root of the image's files: `usr/bin/app` of the image is `root()/usr/bin/app`.
    pub fn root(&self) -> PathBuf {
        self.scratch.path().join(EXTRACTED)
    }
}

/// Unpacks the files of `image` that match `pattern` into a new scratch folder.
pub fn extract(
    runtime: &dyn AppImageRuntime,
    image: &Path,
    pattern: &str,
) -> io::Result<Extracted> {
    let scratch = tempfile::tempdir()?;
    runtime.extract(image, pattern, scratch.path())?;
    // The runtime makes the folder only when something matched.
    fs::create_dir_all(scratch.path().join(EXTRACTED))?;
    Ok(Extracted { scratch })
}

#[cfg(test)]
mod tests;
