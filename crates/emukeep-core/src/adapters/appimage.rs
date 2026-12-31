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

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::capped;

/// The folder the runtime unpacks into, under the folder it runs in.
const EXTRACTED: &str = "squashfs-root";

/// How long an image may take to unpack: far past what a large one needs off a slow SD card, so it
/// only ends an image that will never answer.
const EXTRACT_WAIT: Duration = Duration::from_secs(600);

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
        extract_within(image, pattern, into, EXTRACT_WAIT)
    }
}

/// [`RunsImage`]'s extraction, the image killed once `limit` is over.
fn extract_within(image: &Path, pattern: &str, into: &Path, limit: Duration) -> io::Result<()> {
    let status = capped::output(
        Command::new(image)
            .arg("--appimage-extract")
            .arg(pattern)
            .current_dir(into),
        limit,
    )
    .map_err(|err| {
        if err.kind() == io::ErrorKind::TimedOut {
            io::Error::new(
                err.kind(),
                format!("{} was stopped while extracting: {err}", image.display()),
            )
        } else {
            err
        }
    })?
    .status;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} exited with {status} when asked to extract",
            image.display()
        )))
    }
}

/// A runtime that remembers what it unpacked, so an image read again for the same files (each
/// adapter, `apply` and `launch` all read an install's version) is unpacked once: unpacking runs
/// the image, which takes tens of milliseconds a time.
#[derive(Debug)]
pub struct RemembersImages {
    runtime: std::sync::Arc<dyn AppImageRuntime>,
    kept: std::sync::Mutex<Vec<((PathBuf, String), Extracted)>>,
}

impl RemembersImages {
    /// Remembers what `runtime` unpacks.
    pub fn over(runtime: std::sync::Arc<dyn AppImageRuntime>) -> Self {
        Self {
            runtime,
            kept: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl AppImageRuntime for RemembersImages {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        let key = (image.to_owned(), pattern.to_owned());
        let mut kept = self
            .kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, extracted)) = kept.iter().find(|(known, _)| *known == key) {
            return copy_tree(&extracted.root(), &into.join(EXTRACTED));
        }
        let extracted = extract(self.runtime.as_ref(), image, pattern)?;
        copy_tree(&extracted.root(), &into.join(EXTRACTED))?;
        kept.push((key, extracted));
        Ok(())
    }
}

/// Copies the files under `from` to `to`, keeping their paths.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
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

/// The AppImages of an app in `dir`: files called `<prefix>*.AppImage`, in any case, in name
/// order. A folder, a `.zsync` beside an image and a file of another name are not one.
pub(super) fn named(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut images: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .map(str::to_ascii_lowercase)
                .is_some_and(|name| name.starts_with(prefix) && name.ends_with(".appimage"))
        })
        .collect();
    images.sort();
    images
}

#[cfg(test)]
mod tests;
