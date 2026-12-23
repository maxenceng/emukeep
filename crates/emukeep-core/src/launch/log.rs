//! `launch.log`: what each launch did, kept under [`CAP`] by dropping its oldest lines.

use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The log stays under this many bytes.
pub const CAP: usize = 1024 * 1024;

/// How serious a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Something launch did.
    Step,
    /// Something that is not as it should be, and was gone past.
    Warning,
    /// A step that failed; the launch went on without it.
    Failure,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Warning => "warning",
            Self::Failure => "failure",
        }
    }
}

/// Where the log is: `$XDG_STATE_HOME/emukeep/launch.log` when the variable is set to an absolute
/// path (the XDG rule), else `~/.local/state/emukeep/launch.log`.
pub fn log_path(env: &dyn Fn(&str) -> Option<OsString>, home: &Path) -> PathBuf {
    let state = env("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/state"));
    state.join("emukeep/launch.log")
}

/// One launch's lines, written when it is [flushed](Log::flush).
pub struct Log {
    path: PathBuf,
    now: Box<dyn Fn() -> u64>,
    pending: Vec<String>,
}

impl Log {
    /// A log at `path`, whose lines are stamped with `now`, in seconds since the Unix epoch.
    pub fn at(path: &Path, now: impl Fn() -> u64 + 'static) -> Self {
        Self {
            path: path.to_owned(),
            now: Box::new(now),
            pending: Vec::new(),
        }
    }

    /// Notes `message`, one line for each of its lines that is not blank.
    pub fn note(&mut self, level: Level, message: &str) {
        let stamp = stamp((self.now)());
        for line in message.lines().filter(|line| !line.trim().is_empty()) {
            self.pending
                .push(format!("{stamp} {:<8} {line}\n", level.word()));
        }
    }

    /// Appends what was noted, then drops the oldest lines until the file is under [`CAP`].
    /// A log that cannot be written is told back as the reason, and never stops the launch.
    pub fn flush(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let lines = std::mem::take(&mut self.pending);
        self.write(&lines)
            .err()
            .map(|err| format!("cannot write {}: {err}", self.path.display()))
    }

    fn write(&self, lines: &[String]) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(lines.concat().as_bytes())?;
        drop(file);
        let size = fs::metadata(&self.path)?.len();
        if usize::try_from(size).is_ok_and(|size| size < CAP) {
            return Ok(());
        }
        let text = fs::read(&self.path)?;
        fs::write(&self.path, trimmed(&text))
    }
}

/// `text` without its oldest whole lines, so that what is left is under [`CAP`].
fn trimmed(text: &[u8]) -> &[u8] {
    let mut rest = text;
    while rest.len() >= CAP {
        match rest.iter().position(|&byte| byte == b'\n') {
            Some(end) => rest = &rest[end + 1..],
            None => return &[],
        }
    }
    rest
}

/// `2027-01-15T08:00:00Z` for the seconds since the Unix epoch, in UTC.
fn stamp(seconds: u64) -> String {
    let (days, in_day) = (seconds / 86_400, seconds % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let shifted = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        in_day / 3_600,
        in_day % 3_600 / 60,
        in_day % 60
    )
}
