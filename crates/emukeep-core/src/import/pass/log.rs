//! `import.log`: every detail of a run, one line each, with the time.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::clock::Clock;
use crate::civil::Civil;

/// How serious a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Ok,
    Skip,
    Fail,
    Warn,
    Info,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Skip => "skip",
            Self::Fail => "fail",
            Self::Warn => "warn",
            Self::Info => "info",
        }
    }
}

pub(super) struct Log<'a> {
    path: PathBuf,
    clock: &'a dyn Clock,
    /// Why the log could not be written, said once.
    pub(super) broken: Option<String>,
}

impl<'a> Log<'a> {
    pub(super) fn at(path: &Path, clock: &'a dyn Clock) -> Self {
        Self {
            path: path.to_owned(),
            clock,
            broken: None,
        }
    }

    /// Appends `message`, a line to each of its lines that is not blank.
    pub(super) fn note(&mut self, level: Level, message: &str) {
        let seconds = self
            .clock
            .now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let stamp = format!("{}Z", Civil::of(seconds).iso());
        let lines: String = message
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| format!("{stamp} {:<5} {line}\n", level.word()))
            .collect();
        if let Err(err) = self.append(&lines)
            && self.broken.is_none()
        {
            self.broken = Some(format!("{} cannot be written: {err}", self.path.display()));
        }
    }

    fn append(&self, lines: &str) -> std::io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(lines.as_bytes())
    }
}
