use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::capped;

const EXTRACTED: &str = "squashfs-root";

const EXTRACT_WAIT: Duration = Duration::from_secs(600);

pub trait AppImageRuntime: Send + Sync + fmt::Debug {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RunsImage;

impl AppImageRuntime for RunsImage {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        extract_within(image, pattern, into, EXTRACT_WAIT)
    }
}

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

#[derive(Debug)]
pub struct RemembersImages {
    runtime: std::sync::Arc<dyn AppImageRuntime>,
    kept: std::sync::Mutex<Vec<((PathBuf, String), Extracted)>>,
}

impl RemembersImages {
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

#[derive(Debug)]
pub struct Extracted {
    scratch: tempfile::TempDir,
}

impl Extracted {
    pub fn root(&self) -> PathBuf {
        self.scratch.path().join(EXTRACTED)
    }
}

pub fn extract(
    runtime: &dyn AppImageRuntime,
    image: &Path,
    pattern: &str,
) -> io::Result<Extracted> {
    let scratch = tempfile::tempdir()?;
    runtime.extract(image, pattern, scratch.path())?;
    fs::create_dir_all(scratch.path().join(EXTRACTED))?;
    Ok(Extracted { scratch })
}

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
